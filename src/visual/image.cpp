// WIC runs in the limited reader child. Always choose an explicit Windows decoder.
#include <windows.h>
#include <wincodec.h>
#include <shlwapi.h>
#include <wrl/client.h>
using Microsoft::WRL::ComPtr;
#define READ(x) do {if(FAILED(x))return 0;}while(0)
static int read_image(const BYTE* data,DWORD bytes,bool png,BYTE* pixels,DWORD capacity,UINT* info){
    ComPtr<IStream> stream;
    stream.Attach(SHCreateMemStream(data,bytes));
    if(!stream)return 0;
    ComPtr<IWICBitmapDecoder> decoder;
    READ(CoCreateInstance(png?CLSID_WICPngDecoder:CLSID_WICJpegDecoder,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&decoder)));
    READ(decoder->Initialize(stream.Get(),WICDecodeMetadataCacheOnDemand));
    UINT count=0;
    READ(decoder->GetFrameCount(&count));
    if(count!=1)return 0;
    ComPtr<IWICBitmapFrameDecode> frame;
    READ(decoder->GetFrame(0,&frame));
    UINT w=0,h=0;
    READ(frame->GetSize(&w,&h));
    if(!w||!h||w>16384||h>16384||w*h>capacity/4)return -1;
    info[0]=w;info[1]=h;info[2]=1;
    ComPtr<IWICMetadataQueryReader> query;
    if(SUCCEEDED(frame->GetMetadataQueryReader(&query))){
        PROPVARIANT value={};
        if(SUCCEEDED(query->GetMetadataByName(png?L"/eXIf/{ushort=274}":L"/app1/ifd/{ushort=274}",&value))){
            info[2]=value.vt==VT_UI2?value.uiVal:0;
        }
        PropVariantClear(&value);
    }
    if(info[2]<1||info[2]>8)return 0;
    ComPtr<IWICFormatConverter> convert;
    READ(CoCreateInstance(CLSID_WICDefaultFormatConverter,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&convert)));
    READ(convert->Initialize(frame.Get(),GUID_WICPixelFormat32bppBGRA,WICBitmapDitherTypeNone,nullptr,0.,WICBitmapPaletteTypeCustom));
    READ(convert->CopyPixels(nullptr,w*4,w*h*4,pixels));
    return 1;
}
extern "C" int finder_image(const BYTE* data,DWORD bytes,int png,BYTE* pixels,DWORD capacity,UINT* info) noexcept {
    READ(CoInitializeEx(nullptr,COINIT_MULTITHREADED));
    int status=read_image(data,bytes,png!=0,pixels,capacity,info);
    CoUninitialize();
    return status;
}
