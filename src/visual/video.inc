// Reuse Media's system-only loading and PCM path in the same isolated child.
static BYTE clamp8(int v){return static_cast<BYTE>(v<0?0:v>255?255:v);}
static bool thumbnail(IMFSample* sample,UINT w,UINT h,BYTE* target,UINT tw,UINT th) {
    ComPtr<IMFMediaBuffer> buffer;
    TRY(sample->ConvertToContiguousBuffer(&buffer));
    const DWORD length=w*h*3/2;
    ComPtr<IMF2DBuffer> plane;
    BYTE *raw=nullptr;
    DWORD n=0;
    bool packed=SUCCEEDED(buffer.As(&plane));
    if(packed){
        TRY(plane->GetContiguousLength(&n));
        if(n!=length)return false;
        raw=static_cast<BYTE*>(CoTaskMemAlloc(length));
        if(!raw)return false;
        if(FAILED(plane->ContiguousCopyTo(raw,n))){CoTaskMemFree(raw);return false;}
    }else{
        TRY(buffer->Lock(&raw,nullptr,&n));
        if(n!=length || !raw){buffer->Unlock();return false;}
    }
    for(UINT y=0;y<th;++y)for(UINT x=0;x<tw;++x){
        UINT px=x*w/tw,py=y*h/th;
        int lum=298*(raw[py*w+px]-16);
        UINT uv=w*h+(py/2)*w+(px&~1u);
        int u=raw[uv]-128,v=raw[uv+1]-128;
        *target++=clamp8((lum+516*u+128)>>8);
        *target++=clamp8((lum-100*u-208*v+128)>>8);
        *target++=clamp8((lum+409*v+128)>>8);
        *target++=255;
    }
    if(packed)CoTaskMemFree(raw);else TRY(buffer->Unlock());
    return true;
}
static DWORD movie(const Media& m,const BYTE* src,DWORD size,BYTE* out,DWORD cap,DWORD* info){
    constexpr DWORD video=static_cast<DWORD>(MF_SOURCE_READER_FIRST_VIDEO_STREAM);
    ComPtr<IStream> stream;
    stream.Attach(SHCreateMemStream(src,size));
    if(!stream)return 0;
    ComPtr<IMFByteStream> input;
    TRY(m.stream(stream.Get(),&input));
    ComPtr<IMFAttributes> properties;
    TRY(input.As(&properties));
    TRY(properties->SetString(MF_BYTESTREAM_CONTENT_TYPE,L"video/mp4"));
    ComPtr<IMFSourceReader> reader;
    TRY(m.reader(input.Get(),nullptr,&reader));
    TRY(reader->SetStreamSelection(static_cast<DWORD>(MF_SOURCE_READER_ALL_STREAMS),FALSE));
    TRY(reader->SetStreamSelection(video,TRUE));
    PROPVARIANT duration={};
    TRY(reader->GetPresentationAttribute(static_cast<DWORD>(MF_SOURCE_READER_MEDIASOURCE),MF_PD_DURATION,&duration));
    const auto ticks=duration.vt==VT_UI8?duration.uhVal.QuadPart:0;
    PropVariantClear(&duration);
    if(ticks<10000000 || ticks>3600ULL*10000000)return 0;
    ComPtr<IMFMediaType> native,want,type;
    TRY(reader->GetNativeMediaType(video,0,&native));
    GUID codec;
    TRY(native->GetGUID(MF_MT_SUBTYPE,&codec));
    if(codec!=MFVideoFormat_H264)return 0;
    UINT64 extent=0;
    TRY(native->GetUINT64(MF_MT_FRAME_SIZE,&extent));
    const UINT w=static_cast<UINT>(extent>>32),h=static_cast<UINT>(extent);
    if(w<16||h<16||w>3840||h>3840||(w|h)&1||w*h>8294400)return 0;
    UINT32 rotation=0;
    if(SUCCEEDED(native->GetUINT32(MF_MT_VIDEO_ROTATION,&rotation)) && rotation)return 0;
    TRY(m.type(&want));
    TRY(want->SetGUID(MF_MT_MAJOR_TYPE,MFMediaType_Video));
    TRY(want->SetGUID(MF_MT_SUBTYPE,MFVideoFormat_NV12));
    TRY(reader->SetCurrentMediaType(video,nullptr,want.Get()));
    TRY(reader->GetCurrentMediaType(video,&type));
    GUID format;
    UINT64 decoded=0;
    TRY(type->GetGUID(MF_MT_SUBTYPE,&format));
    TRY(type->GetUINT64(MF_MT_FRAME_SIZE,&decoded));
    if(decoded!=extent||format!=MFVideoFormat_NV12)return 0;
    const UINT longest=w>h?w:h;
    const UINT tw=longest>512?w*512/longest:w,th=longest>512?h*512/longest:h;
    if(!tw||!th||tw*th*4*12>cap)return 0;
    info[0]=tw;info[1]=th;info[2]=static_cast<DWORD>(ticks/10000);info[3]=w;info[4]=h;
    LONGLONG prev=-1;
    for(UINT i=0;i<12;++i){
        const auto point=static_cast<LONGLONG>(ticks*(2*i+1)/24);
        if(ticks>300000000){
            PROPVARIANT pos={};pos.vt=VT_I8;pos.hVal.QuadPart=point;
            TRY(reader->SetCurrentPosition(GUID_NULL,pos));
        }
        bool found=false;
        for(UINT j=0;j<600 && !found;++j){
            ComPtr<IMFSample> sample;
            DWORD flags=0;
            LONGLONG time=0;
            TRY(reader->ReadSample(video,0,nullptr,&flags,&time,&sample));
            if(flags || !sample || time<0 || time>static_cast<LONGLONG>(ticks))return 0;
            LONGLONG len=0;
            if(FAILED(sample->GetSampleDuration(&len))||len<0||len>10000000)len=0;
            if(time+len<=point && time<point)continue;
            if(time<=prev || time>point+10000000)return 0;
            info[5+i]=static_cast<DWORD>(time/10000);
            prev=time;
            found=thumbnail(sample.Get(),w,h,out+i*tw*th*4,tw,th);
            if(!found)return 0;
        }
        if(!found)return 0;
    }
    return 12;
}
extern "C" DWORD finder_video(const BYTE* src,DWORD size,BYTE* out,DWORD cap,DWORD* info,short* audio,DWORD samples) noexcept{
    TRY(CoInitializeEx(nullptr,COINIT_MULTITHREADED));
    DWORD result=0;
    {
        Media m;
        if(m.start&&m.stop&&m.type&&m.stream&&m.reader&&SUCCEEDED(m.start(MF_VERSION,MFSTARTUP_FULL))){
            result=movie(m,src,size,out,cap,info);
            if(result && samples && info[2]<=600000)info[17]=read_pcm(m,src,size,audio,samples,0);
            m.stop();
        }
    }
    CoUninitialize();
    return result;
}
