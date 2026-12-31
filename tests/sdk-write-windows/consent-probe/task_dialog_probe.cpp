// TEST ONLY standalone synthetic native dialog. Not linked into Pidailey and
// cannot create a writable session. No real account, credentials, worker,
// app data or network. Compile against the actual Windows SDK headers, not
// a hand-reconstructed packed ABI. Normal execution requires interactive
// desktop and real click; optional --cancel-probe posts CANCEL only.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <commctrl.h>
#include <iostream>
#include <cwchar>
#include "consent_fence.hpp"
#pragma comment(lib,"user32.lib")
#pragma comment(lib,"comctl32.lib")
#pragma comment(linker,"/manifestdependency:\"type='win32' name='Microsoft.Windows.Common-Controls' version='6.0.0.0' processorArchitecture='*' publicKeyToken='6595b64144ccf1df' language='*'\"")
using namespace pidailey_consent_probe;

struct Probe {
    HWND owner;
    ULONGLONG started;
    bool cancel_probe;
    Fence fence;
    explicit Probe(HWND hwnd, bool cancel):owner(hwnd),started(GetTickCount64()),cancel_probe(cancel),fence(started){}
    bool owner_live() const noexcept {
        DWORD pid=0;
        GetWindowThreadProcessId(owner,&pid);
        return pid==GetCurrentProcessId()&&IsWindow(owner)&&IsWindowVisible(owner);
    }
    bool revoked(ULONGLONG now) const noexcept {
        return cancel_probe&&(now<started||now-started>=2000);
    }
};

static void click_cancel(HWND dialog) noexcept {
    DWORD pid=0;
    GetWindowThreadProcessId(dialog,&pid);
    if (pid==GetCurrentProcessId()&&IsWindow(dialog))
        PostMessageW(dialog,TDM_CLICK_BUTTON,static_cast<WPARAM>(IDCANCEL),0);
}
static HRESULT CALLBACK consent_callback(HWND dialog,UINT notification,WPARAM param,LPARAM, LONG_PTR data) noexcept {
    if (!data) return S_FALSE;
    auto& probe=*reinterpret_cast<Probe*>(data);
    const auto now=GetTickCount64();
    const bool owner=probe.owner_live();
    const bool cancelled=probe.revoked(now);
    if(notification==TDN_TIMER){
        if(!probe.fence.eligible(now,owner,cancelled)){
            probe.fence.cancel();
            click_cancel(dialog); // Never send or synthesize Allow.
        }
    } else if(notification==TDN_BUTTON_CLICKED){
        if(param==static_cast<WPARAM>(kAllow)){
            if(!probe.fence.button(kAllow,now,owner,cancelled)){
                click_cancel(dialog);
                return S_FALSE;
            }
        } else {
            probe.fence.cancel();
        }
    }
    return S_OK;
}

int wmain(int argc,wchar_t** argv){
    if(argc!=2||(std::wcscmp(argv[1],L"--manual")!=0&&std::wcscmp(argv[1],L"--cancel-probe")!=0)){
        std::wcerr<<L"Test-only: --manual or --cancel-probe; no account authority.\n";return 2;
    }
    // Never activate from background service/headless/noninteractive desktop.
    HDESK input=OpenInputDesktop(0,FALSE,DESKTOP_READOBJECTS);
    if(!input){std::wcerr<<L"Interactive desktop unavailable; no consent verified.\n";return 2;}
    wchar_t desktop[64]={};DWORD bytes=0;
    const BOOL named=GetUserObjectInformationW(input,UOI_NAME,desktop,static_cast<DWORD>(sizeof(desktop)),&bytes);
    CloseDesktop(input);
    if(!named||std::wcscmp(desktop,L"Default")!=0){std::wcerr<<L"Default interactive desktop unavailable.\n";return 2;}
    HINSTANCE instance=GetModuleHandleW(nullptr);
    constexpr wchar_t klass[]=L"PidaileySyntheticConsentProbe";
    WNDCLASSW wc={};wc.lpfnWndProc=DefWindowProcW;wc.hInstance=instance;wc.lpszClassName=klass;
    if(!RegisterClassW(&wc)){std::wcerr<<L"Synthetic parent creation failed.\n";return 2;}
    HWND owner=CreateWindowExW(0,klass,L"Pidailey consent test (synthetic, no account)",WS_OVERLAPPEDWINDOW,
      CW_USEDEFAULT,CW_USEDEFAULT,520,260,nullptr,nullptr,instance,nullptr);
    if(!owner){UnregisterClassW(klass,instance);return 2;}
    ShowWindow(owner,SW_SHOWNORMAL);
    UpdateWindow(owner);
    if(GetForegroundWindow()!=owner){
        // Do not force focus or show native consent over another app.
        DestroyWindow(owner);UnregisterClassW(klass,instance);
        std::wcerr<<L"Synthetic parent is not foreground; no consent verified.\n";return 2;
    }
    const bool autoCancel=std::wcscmp(argv[1],L"--cancel-probe")==0;
    Probe probe(owner,autoCancel);
    TASKDIALOG_BUTTON buttons[]={{kAllow,L"Allow (synthetic test only)"}};
    TASKDIALOGCONFIG cfg={};
    cfg.cbSize=static_cast<UINT>(sizeof(cfg));cfg.hwndParent=owner;
    cfg.dwFlags=static_cast<TASKDIALOG_FLAGS>(TDF_ALLOW_DIALOG_CANCELLATION|TDF_CALLBACK_TIMER|TDF_POSITION_RELATIVE_TO_WINDOW);
    cfg.dwCommonButtons=TDCBF_CANCEL_BUTTON;
    cfg.pszWindowTitle=L"Pidailey native consent test";
    cfg.pszMainInstruction=L"Test temporary Local writable terminal consent?";
    cfg.pszContent=L"This is a synthetic dialog probe only. It has no account, local write capability, token or runtime. Cancel is the default.";
    cfg.cButtons=1;cfg.pButtons=buttons;cfg.nDefaultButton=IDCANCEL;
    cfg.pfCallback=consent_callback;cfg.lpCallbackData=reinterpret_cast<LONG_PTR>(&probe);
    int selected=IDCANCEL;
    const HRESULT hr=TaskDialogIndirect(&cfg,&selected,nullptr,nullptr);
    const auto now=GetTickCount64();
    const bool accepted=probe.fence.final_accept(selected,SUCCEEDED(hr),now,probe.owner_live(),probe.revoked(now));
    DestroyWindow(owner);UnregisterClassW(klass,instance);
    if(FAILED(hr)){std::wcerr<<L"TaskDialogIndirect unavailable or failed; native consent is UNVERIFIED.\n";return 2;}
    if(autoCancel && accepted){std::wcerr<<L"Unexpected synthetic cancellation acceptance.\n";return 1;}
    std::wcout<<(accepted?L"SYNTHETIC_ALLOW":L"SYNTHETIC_CANCEL")<<L" — no account authority granted.\n";
    return 0;
}
