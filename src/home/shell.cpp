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
// 휴지통에 들어가지 않고 지워질 파일이면 시작하기 전에 거절한다.
struct Bin:IFileOperationProgressSink{
    LONG n=1;bool refused=false,kept=false;
    STDMETHODIMP QueryInterface(REFIID r,void** o)override{if(r==IID_IUnknown||r==__uuidof(IFileOperationProgressSink)){*o=this;AddRef();return S_OK;}*o=nullptr;return E_NOINTERFACE;}
    STDMETHODIMP_(ULONG) AddRef()override{return ++n;}
    STDMETHODIMP_(ULONG) Release()override{return --n;}
    STDMETHODIMP PreDeleteItem(DWORD f,IShellItem*)override{if(f&TSF_DELETE_RECYCLE_IF_POSSIBLE)return S_OK;refused=true;return E_ABORT;}
    STDMETHODIMP PostDeleteItem(DWORD,IShellItem*,HRESULT r,IShellItem* made)override{kept=SUCCEEDED(r)&&made;return S_OK;}
    STDMETHODIMP StartOperations()override{return S_OK;}
    STDMETHODIMP FinishOperations(HRESULT)override{return S_OK;}
    STDMETHODIMP PreRenameItem(DWORD,IShellItem*,LPCWSTR)override{return E_ABORT;}
    STDMETHODIMP PostRenameItem(DWORD,IShellItem*,LPCWSTR,HRESULT,IShellItem*)override{return S_OK;}
    STDMETHODIMP PreMoveItem(DWORD,IShellItem*,IShellItem*,LPCWSTR)override{return E_ABORT;}
    STDMETHODIMP PostMoveItem(DWORD,IShellItem*,IShellItem*,LPCWSTR,HRESULT,IShellItem*)override{return S_OK;}
    STDMETHODIMP PreCopyItem(DWORD,IShellItem*,IShellItem*,LPCWSTR)override{return E_ABORT;}
    STDMETHODIMP PostCopyItem(DWORD,IShellItem*,IShellItem*,LPCWSTR,HRESULT,IShellItem*)override{return S_OK;}
    STDMETHODIMP PreNewItem(DWORD,IShellItem*,LPCWSTR)override{return E_ABORT;}
    STDMETHODIMP PostNewItem(DWORD,IShellItem*,LPCWSTR,LPCWSTR,DWORD,HRESULT,IShellItem*)override{return S_OK;}
    STDMETHODIMP UpdateProgress(UINT,UINT)override{return S_OK;}
    STDMETHODIMP ResetTimer()override{return S_OK;}
    STDMETHODIMP PauseTimer()override{return S_OK;}
    STDMETHODIMP ResumeTimer()override{return S_OK;}
};
extern "C" {
// 파일 하나를 휴지통으로. 1 보냄, 2 휴지통에 들어갈 수 없어 하지 않음, 0 실패.
int fs_recycle(const wchar_t* path) noexcept {
    ComPtr<IFileOperation> op;ComPtr<IShellItem> item;Bin sink;
    if(FAILED(CoCreateInstance(CLSID_FileOperation,nullptr,CLSCTX_ALL,IID_PPV_ARGS(&op))))return 0;
    // 확인 창을 띄우지 않는 대신 감시자가 영구 삭제를 막는다.
    if(FAILED(op->SetOperationFlags(FOF_ALLOWUNDO|FOF_NO_UI|FOFX_RECYCLEONDELETE|FOFX_EARLYFAILURE|FOFX_ADDUNDORECORD)))return 0;
    if(FAILED(SHCreateItemFromParsingName(path,nullptr,IID_PPV_ARGS(&item))))return 0;
    if(FAILED(op->DeleteItem(item.Get(),&sink)))return 0;
    HRESULT r=op->PerformOperations();
    if(sink.refused)return 2;
    return SUCCEEDED(r)&&sink.kept;
}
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
