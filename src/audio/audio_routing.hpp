// Copyright (c) AP0F. All rights reserved. Free for personal use.
// Redistribution, resale, or claiming authorship of this software
// (in source or compiled form) without credit to AP0F is prohibited.
#pragma once
#ifndef _WIN32_WINNT
#define _WIN32_WINNT 0x0A00
#endif
#include <windows.h>
#include <mmdeviceapi.h>
#include <objbase.h>
#include <algorithm>
#include <string>
#include <vector>

namespace routing {

static constexpr CLSID CLSID_PolicyConfigClient_ = {0x870af99c, 0x171d, 0x4f9e, {0xaf, 0x0d, 0xe6, 0x3d, 0xf4, 0x0c, 0x2b, 0xc9}};
static constexpr IID   IID_IPolicyConfig_        = {0xf8679f50, 0x850a, 0x41cf, {0x9c, 0x72, 0x43, 0x0f, 0x29, 0x02, 0x90, 0xc8}};

struct IPolicyConfig : public IUnknown {
    virtual HRESULT STDMETHODCALLTYPE GetMixFormat(PCWSTR, WAVEFORMATEX**) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetDeviceFormat(PCWSTR, INT, WAVEFORMATEX**) = 0;
    virtual HRESULT STDMETHODCALLTYPE ResetDeviceFormat(PCWSTR) = 0;
    virtual HRESULT STDMETHODCALLTYPE SetDeviceFormat(PCWSTR, WAVEFORMATEX*, WAVEFORMATEX*) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetProcessingPeriod(PCWSTR, INT, PINT64, PINT64) = 0;
    virtual HRESULT STDMETHODCALLTYPE SetProcessingPeriod(PCWSTR, PINT64) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetShareMode(PCWSTR, struct DeviceShareMode*) = 0;
    virtual HRESULT STDMETHODCALLTYPE SetShareMode(PCWSTR, struct DeviceShareMode*) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetPropertyValue(PCWSTR, BOOL, const PROPERTYKEY&, PROPVARIANT*) = 0;
    virtual HRESULT STDMETHODCALLTYPE SetPropertyValue(PCWSTR, BOOL, const PROPERTYKEY&, PROPVARIANT*) = 0;
    virtual HRESULT STDMETHODCALLTYPE SetDefaultEndpoint(PCWSTR wszDeviceId, ERole role) = 0;
    virtual HRESULT STDMETHODCALLTYPE SetEndpointVisibility(PCWSTR, INT) = 0;
};

inline bool setDefaultAudioEndpoint(const std::wstring& deviceId) {
    if (deviceId.empty()) return false;
    const HRESULT com = CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    IPolicyConfig* pc = nullptr;
    HRESULT hr = CoCreateInstance(CLSID_PolicyConfigClient_, nullptr, CLSCTX_ALL, IID_IPolicyConfig_, (void**)&pc);
    bool ok = false;
    if (SUCCEEDED(hr) && pc) {
        const HRESULT h1 = pc->SetDefaultEndpoint(deviceId.c_str(), eConsole);
        const HRESULT h2 = pc->SetDefaultEndpoint(deviceId.c_str(), eMultimedia);
        const HRESULT h3 = pc->SetDefaultEndpoint(deviceId.c_str(), eCommunications);
        ok = SUCCEEDED(h1) && SUCCEEDED(h2) && SUCCEEDED(h3);
        pc->Release();
    }
    if (SUCCEEDED(com)) CoUninitialize();
    return ok;
}

class VoiceMeeterBridge {
public:
    ~VoiceMeeterBridge() { unload(); }

    bool load() {
        if (dll_) return ok_;
        const std::wstring path = findDllPath();
        if (path.empty()) return false;
        dll_ = LoadLibraryW(path.c_str());
        if (!dll_) return false;
        fnLogin_       = (LoginFn)(void*)GetProcAddress(dll_, OBFA("VBVMR_Login"));
        fnLogout_      = (LogoutFn)(void*)GetProcAddress(dll_, OBFA("VBVMR_Logout"));
        fnGetType_     = (GetTypeFn)(void*)GetProcAddress(dll_, OBFA("VBVMR_GetVoicemeeterType"));
        fnRunVm_       = (RunVmFn)(void*)GetProcAddress(dll_, OBFA("VBVMR_RunVoicemeeter"));
        fnSetFloat_    = (SetFloatFn)(void*)GetProcAddress(dll_, OBFA("VBVMR_SetParameterFloat"));
        fnGetFloat_    = (GetFloatFn)(void*)GetProcAddress(dll_, OBFA("VBVMR_GetParameterFloat"));
        fnSetStrW_     = (SetStrWFn)(void*)GetProcAddress(dll_, OBFA("VBVMR_SetParameterStringW"));
        fnGetStrW_     = (GetStrWFn)(void*)GetProcAddress(dll_, OBFA("VBVMR_GetParameterStringW"));
        fnInNum_       = (DevNumFn)(void*)GetProcAddress(dll_, OBFA("VBVMR_Input_GetDeviceNumber"));
        fnInDescW_     = (DevDescWFn)(void*)GetProcAddress(dll_, OBFA("VBVMR_Input_GetDeviceDescW"));
        fnOutNum_      = (DevNumFn)(void*)GetProcAddress(dll_, OBFA("VBVMR_Output_GetDeviceNumber"));
        fnOutDescW_    = (DevDescWFn)(void*)GetProcAddress(dll_, OBFA("VBVMR_Output_GetDeviceDescW"));
        ok_ = fnLogin_ && fnLogout_ && fnGetType_ && fnSetFloat_ && fnSetStrW_;
        if (!ok_) unload();
        return ok_;
    }

    bool isInstalled() {
        if (load()) return true;
        return !findDllPath().empty();
    }

    int runningType() {
        if (!load()) return 0;
        const long rc = fnLogin_();
        int typeOut = 0;
        if (rc == 0) {
            long t = 0;
            if (fnGetType_(&t) == 0 && t > 0) typeOut = (int)t;
        }
        fnLogout_();
        return typeOut;
    }

    bool launch(int preferredType = 3) {
        if (!load() || !fnRunVm_) return false;
        const long rc = fnLogin_();
        const bool ok = fnRunVm_(preferredType) == 0 || rc == 0;
        fnLogout_();
        return ok;
    }

    std::vector<std::wstring> listHardwareOutputs() { return listDevices_(false); }
    std::vector<std::wstring> listHardwareInputs()  { return listDevices_(true); }

    bool readRouting(int& typeOut, std::wstring& hwOutA1, std::wstring& hwIn1) {
        typeOut = 0;
        hwOutA1.clear();
        hwIn1.clear();
        if (!load()) return false;
        if (fnLogin_() != 0) { fnLogout_(); return false; }
        long t = 0;
        if (fnGetType_(&t) == 0 && t > 0) typeOut = (int)t;
        if (fnGetStrW_) {
            wchar_t buf[512] = L"";
            if (fnGetStrW_(OBFA("Bus[0].device.name"), buf) == 0 && buf[0]) hwOutA1 = buf;
            else if (fnGetStrW_(OBFA("Bus[0].device.wdm"), buf) == 0 && buf[0]) hwOutA1 = buf;
            buf[0] = 0;
            if (fnGetStrW_(OBFA("Strip[0].device.name"), buf) == 0 && buf[0]) hwIn1 = buf;
            else if (fnGetStrW_(OBFA("Strip[0].device.wdm"), buf) == 0 && buf[0]) hwIn1 = buf;
        }
        fnLogout_();
        return typeOut > 0;
    }

    bool applyRouting(const std::wstring& hwOutA1, const std::wstring& hwIn1, bool micToB1Only, bool vaioToA1) {
        if (!load()) return false;
        if (fnLogin_() != 0) { fnLogout_(); return false; }
        long vmType = 0;
        fnGetType_(&vmType);
        if (!hwOutA1.empty()) fnSetStrW_(OBFA("Bus[0].device.wdm"), hwOutA1.c_str());
        if (!hwIn1.empty())   fnSetStrW_(OBFA("Strip[0].device.wdm"), hwIn1.c_str());
        fnSetFloat_(OBFA("Bus[0].mute"), 0.0f);
        fnSetFloat_(OBFA("Strip[0].mute"), 0.0f);
        fnSetFloat_(OBFA("Strip[0].B1"), 1.0f);
        fnSetFloat_(OBFA("Strip[0].A1"), micToB1Only ? 0.0f : 1.0f);
        const char* vaioA1 = vmType == 1 ? OBFA("Strip[2].A1") : (vmType == 2 ? OBFA("Strip[3].A1") : OBFA("Strip[5].A1"));
        const char* vaioB1 = vmType == 1 ? OBFA("Strip[2].B1") : (vmType == 2 ? OBFA("Strip[3].B1") : OBFA("Strip[5].B1"));
        const char* vaioMu = vmType == 1 ? OBFA("Strip[2].mute") : (vmType == 2 ? OBFA("Strip[3].mute") : OBFA("Strip[5].mute"));
        fnSetFloat_(vaioMu, 0.0f);
        fnSetFloat_(vaioA1, vaioToA1 ? 1.0f : 0.0f);
        fnSetFloat_(vaioB1, 0.0f);
        fnLogout_();
        return vmType > 0;
    }

private:
    typedef long (__stdcall *LoginFn)();
    typedef long (__stdcall *LogoutFn)();
    typedef long (__stdcall *GetTypeFn)(long*);
    typedef long (__stdcall *RunVmFn)(long);
    typedef long (__stdcall *SetFloatFn)(const char*, float);
    typedef long (__stdcall *GetFloatFn)(const char*, float*);
    typedef long (__stdcall *SetStrWFn)(const char*, const wchar_t*);
    typedef long (__stdcall *GetStrWFn)(const char*, wchar_t*);
    typedef long (__stdcall *DevNumFn)();
    typedef long (__stdcall *DevDescWFn)(long, long*, wchar_t*, wchar_t*);

    HMODULE dll_ = nullptr;
    bool ok_ = false;
    LoginFn fnLogin_ = nullptr;
    LogoutFn fnLogout_ = nullptr;
    GetTypeFn fnGetType_ = nullptr;
    RunVmFn fnRunVm_ = nullptr;
    SetFloatFn fnSetFloat_ = nullptr;
    GetFloatFn fnGetFloat_ = nullptr;
    SetStrWFn fnSetStrW_ = nullptr;
    GetStrWFn fnGetStrW_ = nullptr;
    DevNumFn fnInNum_ = nullptr, fnOutNum_ = nullptr;
    DevDescWFn fnInDescW_ = nullptr, fnOutDescW_ = nullptr;

    void unload() {
        if (dll_) { FreeLibrary(dll_); dll_ = nullptr; }
        ok_ = false;
    }

    std::vector<std::wstring> listDevices_(bool inputs) {
        std::vector<std::wstring> out;
        if (!load()) return out;
        if (fnLogin_() != 0) { fnLogout_(); return out; }
        DevNumFn numFn = inputs ? fnInNum_ : fnOutNum_;
        DevDescWFn descFn = inputs ? fnInDescW_ : fnOutDescW_;
        if (numFn && descFn) {
            const long count = numFn();
            for (long i = 0; i < count; ++i) {
                long type = 0;
                wchar_t name[256] = L"", hwid[256] = L"";
                if (descFn(i, &type, name, hwid) >= 0 && name[0]) {
                    std::wstring nm = name;
                    if (std::none_of(out.begin(), out.end(), [&](const std::wstring& s) { return _wcsicmp(s.c_str(), nm.c_str()) == 0; }))
                        out.push_back(std::move(nm));
                }
            }
        }
        fnLogout_();
        return out;
    }

    static std::wstring regDir(HKEY root, const wchar_t* sub, REGSAM view) {
        HKEY hk = nullptr;
        if (RegOpenKeyExW(root, sub, 0, KEY_QUERY_VALUE | view, &hk) != ERROR_SUCCESS) return L"";
        wchar_t val[MAX_PATH * 2] = L"";
        DWORD sz = sizeof(val) - sizeof(wchar_t), type = 0;
        const bool got = RegQueryValueExW(hk, OBFW(L"UninstallString"), nullptr, &type, (BYTE*)val, &sz) == ERROR_SUCCESS && type == REG_SZ;
        RegCloseKey(hk);
        if (!got) return L"";
        std::wstring s = val;
        if (!s.empty() && s.front() == L'"') s.erase(s.begin());
        const size_t q = s.find(L'"');
        if (q != std::wstring::npos) s.resize(q);
        const size_t slash = s.find_last_of(OBFW(L"\\/"));
        return slash != std::wstring::npos ? s.substr(0, slash) : L"";
    }

    static std::wstring findDllPath() {
        const wchar_t* key = OBFW(L"SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\VB:Voicemeeter {17359A74-1236-5467}");
        std::wstring dir = regDir(HKEY_LOCAL_MACHINE, key, KEY_WOW64_32KEY);
        if (dir.empty()) dir = regDir(HKEY_LOCAL_MACHINE, key, KEY_WOW64_64KEY);
        std::vector<std::wstring> tries;
        if (!dir.empty()) tries.push_back(dir + OBFW(L"\\VoicemeeterRemote64.dll"));
        tries.push_back(OBFW(L"C:\\Program Files (x86)\\VB\\Voicemeeter\\VoicemeeterRemote64.dll"));
        tries.push_back(OBFW(L"C:\\Program Files\\VB\\Voicemeeter\\VoicemeeterRemote64.dll"));
        for (const std::wstring& p : tries)
            if (GetFileAttributesW(p.c_str()) != INVALID_FILE_ATTRIBUTES) return p;
        return L"";
    }
};

inline VoiceMeeterBridge& vmBridge() {
    static VoiceMeeterBridge b;
    return b;
}

}
