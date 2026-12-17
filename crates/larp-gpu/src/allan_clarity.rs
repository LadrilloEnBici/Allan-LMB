//! Allan Clarity Engine: the previous Allan HDR RCAS + depth-gated microcontrast
//! filter, recorded after LMB's successful upscale. Separate resources from NIS
//! so the stock path is unchanged when the experiment is disabled.
use std::{sync::{Mutex, OnceLock}, sync::atomic::{AtomicUsize, AtomicBool, Ordering::Relaxed}};
use windows::Win32::Graphics::{Direct3D12::*, Dxgi::Common::*};
use windows::core::s;
use crate::{barriers::{ACCESS_COPY_DEST, ACCESS_COPY_SOURCE, LAYOUT_COMMON, LAYOUT_UNORDERED_ACCESS}, host::HostList};

const BODY: &str = include_str!("allan_clarity.hlsl");
const FIRST: [u32;6] = [0;6];
const MAX_IN_FLIGHT: usize = 3;
const CONSTANTS: u32 = 8;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static IDLE: Mutex<Vec<Frame>> = Mutex::new(Vec::new());
static APPLIED: AtomicBool = AtomicBool::new(false);

pub(crate) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("ALLAN_LMB_CLARITY").is_ok_and(|v|v=="1") && !crate::host::on_wine())
}
pub(crate) fn active() -> bool { enabled() && APPLIED.load(Relaxed) }
fn source(hdr: bool) -> String {
    format!("#define SHARPEN_MODE 2\n#define SHARPEN_HDR {}\n{BODY}", u8::from(hdr))
}
#[repr(C)]
struct Params { width: u32, height:u32, strength:f32, depth_width:u32, depth_height:u32, has_depth:u32, depth_inverted:u32, pad:u32 }
const _: () = assert!(size_of::<Params>() == CONSTANTS as usize * 4);
struct Pipeline { root: ID3D12RootSignature, pso: ID3D12PipelineState }
fn pipeline(device:&ID3D12Device,hdr:bool) -> Option<&'static Pipeline> {
    static PIPE: [OnceLock<Option<Pipeline>>;2]=[OnceLock::new(),OnceLock::new()];
    PIPE[usize::from(hdr)].get_or_init(|| make_pipeline(device,hdr).map_err(|e|tracing::warn!(%e,hdr,"Allan Clarity pipeline unavailable; native sharpening retained")).ok()).as_ref()
}
fn make_pipeline(device:&ID3D12Device,hdr:bool)->windows::core::Result<Pipeline>{
    let ranges=[
        D3D12_DESCRIPTOR_RANGE { RangeType:D3D12_DESCRIPTOR_RANGE_TYPE_SRV,NumDescriptors:2,BaseShaderRegister:0,RegisterSpace:0,OffsetInDescriptorsFromTableStart:0 },
        D3D12_DESCRIPTOR_RANGE { RangeType:D3D12_DESCRIPTOR_RANGE_TYPE_UAV,NumDescriptors:1,BaseShaderRegister:0,RegisterSpace:0,OffsetInDescriptorsFromTableStart:2 },
    ];
    let params=[
        crate::host::root_param_constants(0,CONSTANTS),
        D3D12_ROOT_PARAMETER { ParameterType:D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE, Anonymous:D3D12_ROOT_PARAMETER_0{DescriptorTable:D3D12_ROOT_DESCRIPTOR_TABLE{NumDescriptorRanges:2,pDescriptorRanges:ranges.as_ptr()}}, ShaderVisibility:D3D12_SHADER_VISIBILITY_ALL }
    ];
    let desc=D3D12_ROOT_SIGNATURE_DESC{NumParameters:2,pParameters:params.as_ptr(),Flags:D3D12_ROOT_SIGNATURE_FLAG_NONE,..Default::default()};
    let code=crate::host::compile(&source(hdr),s!("main"),s!("cs_5_1"))?;
    // SAFETY: the descriptions borrow the local arrays, shader code and blob only during creation.
    unsafe {
        let mut blob=None;
        D3D12SerializeRootSignature(&desc,D3D_ROOT_SIGNATURE_VERSION_1,&mut blob,None)?;
        let blob=blob.ok_or_else(windows::core::Error::empty)?;
        let root:ID3D12RootSignature=device.CreateRootSignature(0,std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(),blob.GetBufferSize()))?;
        let pso=device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC{pRootSignature:std::mem::transmute_copy(&root),CS:D3D12_SHADER_BYTECODE{pShaderBytecode:code.as_ptr().cast(),BytecodeLength:code.len()},..Default::default()})?;
        Ok(Pipeline{root,pso})
    }
}
// Each outstanding recorded pass owns its own copy and descriptors. The
// resource is returned only when LMB releases the list's held objects.
struct Frame { copy:ID3D12Resource, views:ID3D12DescriptorHeap, key:(u64,u32,i32) }
struct Lease(Option<Frame>);
impl Drop for Lease {
    fn drop(&mut self) { if let Some(frame)=self.0.take() {
        let mut idle=IDLE.lock().unwrap_or_else(|e|e.into_inner());
        if idle.is_empty() { idle.push(frame); } else { LIVE.fetch_sub(1,Relaxed); }
    } }
}
fn frame(device:&ID3D12Device,desc:&D3D12_RESOURCE_DESC)->Option<Lease>{
    let key=(desc.Width,desc.Height,desc.Format.0);
    {
        let mut idle=IDLE.lock().unwrap_or_else(|e|e.into_inner());
        if let Some(i)=idle.iter().position(|f|f.key==key) { return Some(Lease(Some(idle.swap_remove(i)))); }
        // A resolution change must not keep an old idle allocation.
        LIVE.fetch_sub(idle.len(),Relaxed);idle.clear();
    }
    LIVE.fetch_update(Relaxed,Relaxed,|v|(v<MAX_IN_FLIGHT).then_some(v+1)).ok()?;
    let made=(|| -> windows::core::Result<Frame> {
        let heap=D3D12_HEAP_PROPERTIES{Type:D3D12_HEAP_TYPE_DEFAULT,..Default::default()};
        let td=D3D12_RESOURCE_DESC{MipLevels:1,Alignment:0,Layout:D3D12_TEXTURE_LAYOUT_UNKNOWN,Flags:D3D12_RESOURCE_FLAG_NONE,..*desc};
        let mut copy=None;
        // SAFETY: descriptions live during creation and are plain texture/heap descriptions.
        unsafe {
            device.CreateCommittedResource(&heap,D3D12_HEAP_FLAG_NONE,&td,D3D12_RESOURCE_STATE_COMMON,None,&mut copy)?;
            let copy=copy.ok_or_else(windows::core::Error::empty)?;
            crate::hostmem::committed(crate::hostmem::Pool::Sharpen,&heap,&copy);
            crate::residency::set_resource(device,&copy,crate::residency::Priority::Critical);
            let views:ID3D12DescriptorHeap=device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC{Type:D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,NumDescriptors:3,Flags:D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,NodeMask:0})?;
            Ok(Frame{copy,views,key})
        }
    })();
    match made {Ok(f)=>Some(Lease(Some(f))),Err(e)=>{LIVE.fetch_sub(1,Relaxed);tracing::warn!(%e,"Allan Clarity allocation failed; native sharpening retained");None}}
}
fn depth_format(format:DXGI_FORMAT)->Option<DXGI_FORMAT>{
    // Deliberately avoid casting a fully typed DSV resource to another format.
    match format {
        DXGI_FORMAT_R32_TYPELESS|DXGI_FORMAT_R32_FLOAT=>Some(DXGI_FORMAT_R32_FLOAT),
        DXGI_FORMAT_R32G8X24_TYPELESS|DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS=>Some(DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS),
        DXGI_FORMAT_R24G8_TYPELESS|DXGI_FORMAT_R24_UNORM_X8_TYPELESS=>Some(DXGI_FORMAT_R24_UNORM_X8_TYPELESS),
        DXGI_FORMAT_R16_TYPELESS|DXGI_FORMAT_R16_UNORM=>Some(DXGI_FORMAT_R16_UNORM),
        _=>None,
    }
}
fn srv(format:DXGI_FORMAT)->D3D12_SHADER_RESOURCE_VIEW_DESC {
    D3D12_SHADER_RESOURCE_VIEW_DESC{Format:format,ViewDimension:D3D12_SRV_DIMENSION_TEXTURE2D,Shader4ComponentMapping:D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,Anonymous:D3D12_SHADER_RESOURCE_VIEW_DESC_0{Texture2D:D3D12_TEX2D_SRV{MostDetailedMip:0,MipLevels:1,..Default::default()}}}
}
fn supports(device:&ID3D12Device,format:DXGI_FORMAT,store:bool)->bool {
    let mut s=D3D12_FEATURE_DATA_FORMAT_SUPPORT{Format:format,..Default::default()};
    // SAFETY: plain query into a live initialized struct.
    unsafe {device.CheckFeatureSupport(D3D12_FEATURE_FORMAT_SUPPORT,(&raw mut s).cast(),size_of_val(&s) as u32)}.is_ok()
        && s.Support1.0&D3D12_FORMAT_SUPPORT1_SHADER_LOAD.0!=0
        && (!store||(s.Support1.0&D3D12_FORMAT_SUPPORT1_TYPED_UNORDERED_ACCESS_VIEW.0!=0 && s.Support2.0&D3D12_FORMAT_SUPPORT2_UAV_TYPED_STORE.0!=0))
}
/// The caller has bound the upscaler's depth in NON_PIXEL_SHADER_RESOURCE and
/// output in UAV. Skip if a valid depth view or supported output is unavailable;
/// the stock LMB sharpener then runs normally.
pub(crate) fn record(list:&HostList,state:&mut crate::draw::State,output:&ID3D12Resource,depth:&ID3D12Resource,depth_inverted:bool,hdr:bool,render:[u32;2],upscale:[u32;2])->bool {
    if !enabled(){return false}
    let Some(host)=crate::host::host() else {return false};
    // SAFETY: both resources are the live, tracked upscaler inputs/output.
    let (desc,dd)=unsafe{(output.GetDesc(),depth.GetDesc())};
    let Some(df)=depth_format(dd.Format) else {return false};
    let plain=|d:&D3D12_RESOURCE_DESC|d.Dimension==D3D12_RESOURCE_DIMENSION_TEXTURE2D&&d.DepthOrArraySize==1&&d.SampleDesc.Count==1;
    if !plain(&desc)||!plain(&dd)||dd.Flags.0&D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE.0!=0||desc.Flags.0&D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS.0==0
        ||!supports(&host.device,desc.Format,true)||!supports(&host.device,df,false){return false}
    let (w,h)=(upscale[0].min(desc.Width as u32),upscale[1].min(desc.Height));
    let (dw,dh)=(render[0].min(dd.Width as u32),render[1].min(dd.Height));
    if w==0||h==0||dw==0||dh==0{return false}
    let Some(p)=pipeline(&host.device,hdr) else {return false};
    let Some(lease)=frame(&host.device,&desc) else {return false};
    let f=lease.0.as_ref().unwrap();
    let strength=crate::sharpen::strength();
    let params=Params{width:w,height:h,strength:if strength>0.0{strength}else{0.5},depth_width:dw,depth_height:dh,has_depth:1,depth_inverted:u32::from(depth_inverted),pad:0};
    let write=D3D12_UNORDERED_ACCESS_VIEW_DESC{Format:desc.Format,ViewDimension:D3D12_UAV_DIMENSION_TEXTURE2D,Anonymous:D3D12_UNORDERED_ACCESS_VIEW_DESC_0{Texture2D:D3D12_TEX2D_UAV{MipSlice:0,PlaneSlice:0}}};
    let location=|texture:&ID3D12Resource|D3D12_TEXTURE_COPY_LOCATION{pResource:unsafe{std::mem::transmute_copy(texture)},Type:D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,Anonymous:D3D12_TEXTURE_COPY_LOCATION_0{SubresourceIndex:0}};
    let [out_there,out_back]=crate::barriers::around(output,FIRST,LAYOUT_UNORDERED_ACCESS,ACCESS_COPY_SOURCE);
    let [copy_there,copy_back]=crate::barriers::around(&f.copy,FIRST,LAYOUT_COMMON,ACCESS_COPY_DEST);
    crate::cardzones::own(list,"layer: Allan Clarity depth-protected HDR");
    crate::barriers::flush(list);
    list.mark_work();
    let l=&list.list;
    // SAFETY: descriptor slots are private to this lease, held until the list
    // releases it. Both textures and the pipeline stay alive for execution.
    list.foreign(||unsafe{
        let base=f.views.GetCPUDescriptorHandleForHeapStart().ptr;
        let step=host.device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
        let cpu=|i:usize|D3D12_CPU_DESCRIPTOR_HANDLE{ptr:base+i*step};
        host.device.CreateShaderResourceView(&f.copy,Some(&srv(desc.Format)),cpu(0));
        host.device.CreateShaderResourceView(depth,Some(&srv(df)),cpu(1));
        host.device.CreateUnorderedAccessView(output,None::<&ID3D12Resource>,Some(&write),cpu(2));
        crate::barriers::record_textures(l,&[out_there,copy_there]);
        l.CopyTextureRegion(&location(&f.copy),0,0,0,&location(output),None);
        crate::barriers::record_textures(l,&[out_back,copy_back]);
        l.SetDescriptorHeaps(&[Some(f.views.clone())]);
        l.SetComputeRootSignature(&p.root);l.SetPipelineState(&p.pso);
        l.SetComputeRoot32BitConstants(0,CONSTANTS,(&raw const params).cast(),0);
        l.SetComputeRootDescriptorTable(1,f.views.GetGPUDescriptorHandleForHeapStart());
        l.Dispatch(w.div_ceil(8),h.div_ceil(8),1);
    });
    list.keep(depth);list.keep(output);list.hold(Box::new(lease));
    state.after_foreign(list);
    if !APPLIED.swap(true,Relaxed){tracing::info!(hdr,"Allan Clarity Engine active");}
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn clarity_compiles_sdr_and_hdr() { for hdr in [false,true]{assert!(!crate::host::compile(&source(hdr),s!("main"),s!("cs_5_1")).unwrap().is_empty());} }
    #[test] fn refuses_typed_dsv_cast() {assert!(depth_format(DXGI_FORMAT_D32_FLOAT).is_none());assert_eq!(depth_format(DXGI_FORMAT_R32_TYPELESS),Some(DXGI_FORMAT_R32_FLOAT));}
}

