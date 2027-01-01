// WIC runs in the limited reader child. Always choose an explicit Windows decoder.
#include <windows.h>
#include <wincodec.h>
#include <shlwapi.h>
#include <wrl/client.h>
using Microsoft::WRL::ComPtr;
#define READ(x) do {if(FAILED(x))return 0;}while(0)
static int read_image(const BYTE* data,DWORD bytes,bool png,bool preview,BYTE* pixels,DWORD capacity,UINT* info){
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
    if(!w||!h||w>16384||h>16384||w*h>(preview&&!png?50000000u:9000000u))return -1;
    info[3]=w;info[4]=h;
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
    ComPtr<IWICBitmapSource> source;
    READ(frame.As(&source));
    if(preview && (w>256||h>256)){
        ComPtr<IWICImagingFactory> factory;
        READ(CoCreateInstance(CLSID_WICImagingFactory,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&factory)));
        UINT tw=w>=h?256u:max(1u,w*256/h),th=h>=w?256u:max(1u,h*256/w);
        if(!png && w*h>9000000){
            // WIC가 실제로 제공하는 축소 격자만 허용한다.
            ComPtr<IWICBitmapSourceTransform> transform;
            READ(frame.As(&transform));
            UINT a=tw,b=th;
            READ(transform->GetClosestSize(&a,&b));
            if(!a||!b||a>w||b>h||a*b>2000000)return -1;
            WICPixelFormatGUID fmt=GUID_WICPixelFormat24bppBGR;
            READ(transform->GetClosestPixelFormat(&fmt));
            if(fmt!=GUID_WICPixelFormat24bppBGR)return -1;
            ComPtr<IWICBitmap> sample;
            READ(factory->CreateBitmap(a,b,fmt,WICBitmapCacheOnLoad,&sample));
            WICRect area={0,0,(INT)a,(INT)b};
            ComPtr<IWICBitmapLock> lock;
            READ(sample->Lock(&area,WICBitmapLockWrite,&lock));
            UINT stride=0,len=0;
            BYTE* dest=nullptr;
            READ(lock->GetStride(&stride));
            READ(lock->GetDataPointer(&len,&dest));
            READ(transform->CopyPixels(nullptr,a,b,&fmt,WICBitmapTransformRotate0,stride,len,dest));
            lock.Reset();
            READ(sample.As(&source));
        }
        ComPtr<IWICBitmapScaler> scaler;
        READ(factory->CreateBitmapScaler(&scaler));
        READ(scaler->Initialize(source.Get(),tw,th,WICBitmapInterpolationModeFant));
        READ(scaler.As(&source));
        w=tw;h=th;info[0]=w;info[1]=h;
    }
    if(w*h>capacity/4)return -1;
    ComPtr<IWICFormatConverter> convert;
    READ(CoCreateInstance(CLSID_WICDefaultFormatConverter,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&convert)));
    READ(convert->Initialize(source.Get(),GUID_WICPixelFormat32bppBGRA,WICBitmapDitherTypeNone,nullptr,0.,WICBitmapPaletteTypeCustom));
    READ(convert->CopyPixels(nullptr,w*4,w*h*4,pixels));
    return 1;
}
extern "C" int finder_image(const BYTE* data,DWORD bytes,int png,BYTE* pixels,DWORD capacity,UINT* info) noexcept {
    READ(CoInitializeEx(nullptr,COINIT_MULTITHREADED));
    int status=read_image(data,bytes,(png&1)!=0,(png&2)!=0,pixels,capacity,info);
    CoUninitialize();
    return status;
}
