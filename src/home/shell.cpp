// COM이 필요한 Windows 셸 기능. 경로는 모두 \\?\ 없는 보통 모양으로 받는다.
#include <windows.h>
#include <shlobj.h>
#include <shobjidl.h>
#include <shlwapi.h>
#include <wrl/client.h>
using Microsoft::WRL::ComPtr;
// 메일이나 메신저에 놓을 수 있는 자료. 복사만 허용해 원본이 옮겨지지 않게 한다.
static ComPtr<IDataObject> data(const wchar_t* path){
    PIDLIST_ABSOLUTE p=nullptr;ComPtr<IShellFolder> up;PCUITEMID_CHILD child=nullptr;ComPtr<IDataObject> d;
    if(SUCCEEDED(SHParseDisplayName(path,nullptr,&p,0,nullptr))){
        if(SUCCEEDED(SHBindToParent(p,IID_PPV_ARGS(&up),&child)))up->GetUIObjectOf(nullptr,1,&child,__uuidof(IDataObject),nullptr,(void**)d.GetAddressOf());
        CoTaskMemFree(p);
    }
    return d;
}
extern "C" {
// 폴더를 고른다. 1 고름, 0 취소.
int fs_pick(HWND owner,const wchar_t* title,wchar_t* out,UINT size) noexcept {
    ComPtr<IFileOpenDialog> d;
    if(FAILED(CoCreateInstance(CLSID_FileOpenDialog,nullptr,CLSCTX_INPROC_SERVER,IID_PPV_ARGS(&d))))return 0;
    DWORD o=0;d->GetOptions(&o);
    d->SetOptions(o|FOS_PICKFOLDERS|FOS_FORCEFILESYSTEM|FOS_NOCHANGEDIR|FOS_PATHMUSTEXIST);
    d->SetTitle(title);
    ComPtr<IShellItem> item;LPWSTR p=nullptr;
    if(FAILED(d->Show(owner))||FAILED(d->GetResult(&item))||FAILED(item->GetDisplayName(SIGDN_FILESYSPATH,&p)))return 0;
    int ok=wcslen(p)<size;
    if(ok)wcscpy_s(out,size,p);
    CoTaskMemFree(p);
    return ok;
}
int fs_reveal(const wchar_t* path) noexcept {
    PIDLIST_ABSOLUTE p=nullptr;
    if(FAILED(SHParseDisplayName(path,nullptr,&p,0,nullptr)))return 0;
    HRESULT r=SHOpenFolderAndSelectItems(p,0,nullptr,0);
    CoTaskMemFree(p);
    return SUCCEEDED(r);
}
int fs_drag(HWND from,const wchar_t* path) noexcept {
    auto d=data(path);DWORD effect=0;
    return d&&SUCCEEDED(SHDoDragDrop(from,d.Get(),nullptr,DROPEFFECT_COPY|DROPEFFECT_LINK,&effect));
}
int fs_copy(const wchar_t* path) noexcept {
    auto d=data(path);
    return d&&SUCCEEDED(OleSetClipboard(d.Get()))&&SUCCEEDED(OleFlushClipboard());
}
// 시험용. 실제 클립보드 대신 자료 개체 안의 파일 경로를 확인한다.
int fs_data_path(const wchar_t* path,wchar_t* out,UINT size) noexcept {
    auto d=data(path);
    FORMATETC f={CF_HDROP,nullptr,DVASPECT_CONTENT,-1,TYMED_HGLOBAL};STGMEDIUM m={};
    if(!d||FAILED(d->GetData(&f,&m)))return 0;
    int n=DragQueryFileW((HDROP)m.hGlobal,0,out,size);
    ReleaseStgMedium(&m);
    return n;
}
}
