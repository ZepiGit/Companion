#include "identity.h"
#include <tlhelp32.h>
#include <iostream>

using namespace companion::native_overlay;
namespace {
const char* last_stage = "arguments";
std::uintptr_t module_base(DWORD pid, const std::wstring& name, const ImageIdentity* expected = nullptr) {
    last_stage = "module-enumeration";
    const auto snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE,pid);
    if (snapshot == INVALID_HANDLE_VALUE) return 0;
    MODULEENTRY32W entry{sizeof(entry)}; std::uintptr_t result{};
    if (Module32FirstW(snapshot,&entry)) do { if (_wcsicmp(entry.szModule,name.c_str()) == 0) {
        if (expected) { const auto identity = image_identity(entry.szExePath); if (!identity || *identity != *expected) continue; }
        result = reinterpret_cast<std::uintptr_t>(entry.modBaseAddr); break;
    } } while (Module32NextW(snapshot,&entry));
    CloseHandle(snapshot); return result;
}
bool remote_call(HANDLE process, std::uintptr_t function, void* argument, DWORD& result) {
    last_stage = "CreateRemoteThread";
    const auto thread = CreateRemoteThread(process,nullptr,0,reinterpret_cast<LPTHREAD_START_ROUTINE>(function),argument,0,nullptr);
    if (!thread) return false;
    last_stage = "WaitForRemoteThread";
    const auto wait = WaitForSingleObject(thread,10000);
    const auto okay = wait == WAIT_OBJECT_0 && GetExitCodeThread(thread,&result); CloseHandle(thread);
    if (!okay && wait == WAIT_TIMEOUT) SetLastError(ERROR_TIMEOUT);
    return okay;
}
std::uintptr_t remote_export(DWORD pid, const std::filesystem::path& dll, const char* name) {
    const auto identity = image_identity(dll); if (!identity) return 0;
    const auto remote = module_base(pid,dll.filename().wstring(),&*identity);
    const auto local = LoadLibraryExW(dll.c_str(),nullptr,DONT_RESOLVE_DLL_REFERENCES);
    if (!remote || !local) { if (local) FreeLibrary(local); return 0; }
    const auto function = GetProcAddress(local,name);
    const auto address = function ? remote + reinterpret_cast<std::uintptr_t>(function) - reinterpret_cast<std::uintptr_t>(local) : 0;
    FreeLibrary(local); return address;
}
HWND find_window(DWORD pid, bool harness) {
    struct Search { DWORD pid; bool harness; HWND found{}; bool ambiguous{}; } search{pid,harness};
    EnumWindows([](HWND window, LPARAM parameter) -> BOOL {
        auto& value = *reinterpret_cast<Search*>(parameter); DWORD owner{}; GetWindowThreadProcessId(window,&owner); RECT client{};
        wchar_t class_name[128]{}; GetClassNameW(window,class_name,128);
        if (owner == value.pid && (IsWindowVisible(window) || (value.harness && std::wstring(class_name) == L"CompanionOwnDX11Harness"))
            && GetClientRect(window,&client) && client.right >= 640 && client.bottom >= 480) {
            if (value.found) value.ambiguous = true; else value.found = window;
        }
        return TRUE;
    },reinterpret_cast<LPARAM>(&search));
    return search.ambiguous ? nullptr : search.found;
}
bool load_dll(HANDLE process, DWORD pid, const std::filesystem::path& dll) {
    const auto load = GetProcAddress(GetModuleHandleW(L"kernel32.dll"),"LoadLibraryW"); HMODULE containing{};
    if (!load || !GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,reinterpret_cast<const wchar_t*>(load),&containing)) return false;
    const auto remote = module_base(pid,module_path(containing).filename().wstring()); if (!remote) return false;
    const auto bytes = (dll.wstring().size() + 1) * sizeof(wchar_t);
    last_stage = "VirtualAllocEx-DLL-path";
    auto* memory = VirtualAllocEx(process,nullptr,bytes,MEM_COMMIT | MEM_RESERVE,PAGE_READWRITE); if (!memory) return false;
    SIZE_T written{}; DWORD result{};
    last_stage = "WriteProcessMemory-DLL-path";
    const auto okay = WriteProcessMemory(process,memory,dll.c_str(),bytes,&written) && written == bytes
        && remote_call(process,remote + reinterpret_cast<std::uintptr_t>(load) - reinterpret_cast<std::uintptr_t>(containing),memory,result);
    if (okay) VirtualFreeEx(process,memory,0,MEM_RELEASE);
    // On timeout, do not free arguments that may still be in use. No stealth, no retry.
    const auto identity = image_identity(dll);
    return okay && identity && module_base(pid,dll.filename().wstring(),&*identity);
}
DWORD inject(HANDLE process, DWORD pid, const std::filesystem::path& image_path, const std::filesystem::path& dll, TargetKind kind,
    const std::optional<std::array<unsigned char,32>>& approved_sha, bool fixture, bool stop) {
    USHORT machine{}, native_machine{};
    last_stage = "target-architecture";
    if (!IsWow64Process2(process,&machine,&native_machine) || machine != IMAGE_FILE_MACHINE_UNKNOWN || native_machine != IMAGE_FILE_MACHINE_AMD64) return ERROR_NOT_SUPPORTED;
    std::vector<wchar_t> actual_path(32768); DWORD length = static_cast<DWORD>(actual_path.size());
    if (!QueryFullProcessImageNameW(process,0,actual_path.data(),&length)) return GetLastError();
    const std::filesystem::path actual(std::wstring(actual_path.data(),length));
    last_stage = "target-image-verification";
    if (!target_basename_allowed(actual,kind)) return ERROR_ACCESS_DENIED;
    const auto expected = image_identity(image_path), observed = image_identity(actual);
    if (!expected || !observed || *expected != *observed || (kind == TargetKind::League && (!approved_sha || observed->sha256 != *approved_sha))) return ERROR_ACCESS_DENIED;
    Bootstrap bootstrap; bootstrap.process_id = pid; bootstrap.kind = kind; bootstrap.fixture = fixture ? 1U : 0U;
    bootstrap.created_at = process_creation_time(process); bootstrap.image = *observed;
    last_stage = "target-window-binding";
    bootstrap.window = reinterpret_cast<std::uint64_t>(find_window(pid,kind == TargetKind::Harness));
    if (!bootstrap.created_at || !bootstrap.window) return ERROR_NOT_READY;
    if (!std::filesystem::is_regular_file(dll)) return ERROR_FILE_NOT_FOUND;
    if (!stop && !load_dll(process,pid,dll)) return GetLastError() ? GetLastError() : ERROR_DLL_INIT_FAILED;
    const auto entry = remote_export(pid,dll,stop ? "StopNativeOverlay" : "StartNativeOverlay");
    if (!entry) return ERROR_PROC_NOT_FOUND;
    DWORD result{};
    if (stop) { const auto okay = remote_call(process,entry,nullptr,result); if (okay) last_stage = "StopNativeOverlay-return"; return okay ? result : GetLastError(); }
    last_stage = "VirtualAllocEx-bootstrap";
    auto* argument = VirtualAllocEx(process,nullptr,sizeof(bootstrap),MEM_COMMIT | MEM_RESERVE,PAGE_READWRITE); if (!argument) return GetLastError();
    SIZE_T written{};
    last_stage = "WriteProcessMemory-bootstrap";
    const auto okay = WriteProcessMemory(process,argument,&bootstrap,sizeof(bootstrap),&written) && written == sizeof(bootstrap)
        && remote_call(process,entry,argument,result);
    if (okay) VirtualFreeEx(process,argument,0,MEM_RELEASE);
    if (okay) last_stage = "StartNativeOverlay-return";
    return okay ? result : GetLastError();
}
}
int wmain(int argc, wchar_t** argv) {
    bool league{}, stop{}, fixture{}; DWORD pid{}; std::filesystem::path image;
    std::optional<std::array<unsigned char,32>> approved_sha; std::wstring harness_arguments;
    for (int i = 1; i < argc; ++i) {
        const std::wstring argument(argv[i]);
        if (argument == L"--league") league = true;
        else if (argument == L"--stop") stop = true;
        else if (argument == L"--pid" && i + 1 < argc) { try { const auto parsed = std::stoull(argv[++i]); if (!parsed || parsed > MAXDWORD) return 2; pid = static_cast<DWORD>(parsed); } catch (...) { return 2; } }
        else if (argument == L"--exe" && i + 1 < argc) image = argv[++i];
        else if (argument == L"--sha256" && i + 1 < argc) { approved_sha = parse_sha256(argv[++i]); if (!approved_sha) return 2; }
        else if (argument == L"--harness") {}
        else if (argument == L"--hidden" || argument == L"--fullscreen" || argument == L"--fixture" || argument == L"--long" || argument == L"--mrt" || argument == L"--uav" || argument == L"--fixture-reconnect" || argument == L"--native-stop" || argument == L"--recreate") {
            harness_arguments += L" " + argument; if (argument == L"--fixture") fixture = true;
        } else { std::cerr << "Invalid argument\n"; return 2; }
    }
    const auto directory = module_path().parent_path(), dll = directory / L"CompanionNativeOverlay.dll";
    if (league) {
        if (!pid || image.empty() || !approved_sha || !harness_arguments.empty()) { std::cerr << "League requires explicit --pid --exe --sha256; no automatic target or privilege change\n"; return 2; }
        // No debug privilege, no workaround for access denied, and no kill of a foreign process.
        const auto process = OpenProcess(native_injection_access,FALSE,pid);
        if (!process) { std::cerr << "OpenProcess WinError=" << GetLastError() << '\n'; return 3; }
        const auto result = inject(process,pid,image,dll,TargetKind::League,approved_sha,false,stop); CloseHandle(process);
        std::cout << "native League operation stage=" << last_stage << " WinError=" << result << " (DLL remains resident after stop)\n"; return result ? 4 : 0;
    }
    if (pid || !image.empty() || approved_sha || stop) return 2;
    image = directory / L"CompanionOverlayHarness.exe"; auto command = L"\"" + image.wstring() + L"\"" + harness_arguments;
    STARTUPINFOW startup{sizeof(startup)}; PROCESS_INFORMATION child{};
    if (!CreateProcessW(image.c_str(),command.data(),nullptr,nullptr,FALSE,0,nullptr,directory.c_str(),&startup,&child)) return 3;
    CloseHandle(child.hThread); WaitForInputIdle(child.hProcess,5000);
    // Same initial access mask as the game path. No FullAccess blind spot.
    const auto injection_handle = OpenProcess(native_injection_access,FALSE,child.dwProcessId);
    const auto result = injection_handle ? inject(injection_handle,child.dwProcessId,image,dll,TargetKind::Harness,{},fixture,false) : GetLastError();
    if (injection_handle) CloseHandle(injection_handle);
    std::cout << "own native harness pid=" << child.dwProcessId << " bootstrap WinError=" << result << '\n';
    if (result) { TerminateProcess(child.hProcess,5); WaitForSingleObject(child.hProcess,5000); CloseHandle(child.hProcess); return 5; }
    const auto wait = WaitForSingleObject(child.hProcess,70000); DWORD code{}; GetExitCodeProcess(child.hProcess,&code); CloseHandle(child.hProcess);
    return wait == WAIT_OBJECT_0 ? static_cast<int>(code) : 6;
}
