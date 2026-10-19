#include "platform.h"
#include <tlhelp32.h>
#include <iostream>

using namespace companion::native_overlay;
namespace {
std::uintptr_t remote_module(DWORD pid, const std::wstring& name) {
    const auto snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE,pid);
    if (snapshot == INVALID_HANDLE_VALUE) return 0;
    MODULEENTRY32W entry{sizeof(entry)};
    std::uintptr_t result{};
    if (Module32FirstW(snapshot,&entry)) do {
        if (_wcsicmp(entry.szModule,name.c_str()) == 0) { result = reinterpret_cast<std::uintptr_t>(entry.modBaseAddr); break; }
    } while (Module32NextW(snapshot,&entry));
    CloseHandle(snapshot); return result;
}
bool call_remote(HANDLE process, LPTHREAD_START_ROUTINE address, void* argument, DWORD& exit_code) {
    const auto thread = CreateRemoteThread(process,nullptr,0,address,argument,0,nullptr);
    if (!thread) return false;
    const auto wait = WaitForSingleObject(thread,10000);
    const bool result = wait == WAIT_OBJECT_0 && GetExitCodeThread(thread,&exit_code);
    CloseHandle(thread); return result;
}
bool inject_own_child(const PROCESS_INFORMATION& child, const std::filesystem::path& dll) {
    const auto kernel = GetModuleHandleW(L"kernel32.dll");
    const auto load = GetProcAddress(kernel,"LoadLibraryW");
    HMODULE containing{};
    if (!load || !GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        reinterpret_cast<const wchar_t*>(load),&containing)) return false;
    const auto remote_base = remote_module(child.dwProcessId,module_path(containing).filename().wstring());
    if (!remote_base) return false;
    const auto remote_load = remote_base + reinterpret_cast<std::uintptr_t>(load) - reinterpret_cast<std::uintptr_t>(containing);
    const auto bytes = (dll.wstring().size() + 1) * sizeof(wchar_t);
    auto* remote_path = VirtualAllocEx(child.hProcess,nullptr,bytes,MEM_COMMIT | MEM_RESERVE,PAGE_READWRITE);
    if (!remote_path) return false;
    SIZE_T written{}; DWORD status{};
    const bool loaded = WriteProcessMemory(child.hProcess,remote_path,dll.c_str(),bytes,&written) && written == bytes
        && call_remote(child.hProcess,reinterpret_cast<LPTHREAD_START_ROUTINE>(remote_load),remote_path,status);
    // Bei einem Timeout darf ein noch laufender LoadLibrary-Aufruf den Pfad behalten.
    if (loaded) VirtualFreeEx(child.hProcess,remote_path,0,MEM_RELEASE);
    if (!loaded) return false;
    const auto remote_dll = remote_module(child.dwProcessId,dll.filename().wstring());
    const auto local_dll = LoadLibraryExW(dll.c_str(),nullptr,DONT_RESOLVE_DLL_REFERENCES);
    if (!remote_dll || !local_dll) { if (local_dll) FreeLibrary(local_dll); return false; }
    const auto start = GetProcAddress(local_dll,"StartOverlay");
    const auto address = start ? remote_dll + reinterpret_cast<std::uintptr_t>(start) - reinterpret_cast<std::uintptr_t>(local_dll) : 0;
    FreeLibrary(local_dll);
    return address && call_remote(child.hProcess,reinterpret_cast<LPTHREAD_START_ROUTINE>(address),nullptr,status) && status == ERROR_SUCCESS;
}
}
int wmain(int argc, wchar_t** argv) {
    // Kein PID-Argument: nur ein gerade von diesem Programm erzeugter Kindprozess.
    std::wstring arguments;
    for (int i = 1; i < argc; ++i) {
        const std::wstring value(argv[i]);
        if (value != L"--hidden" && value != L"--fullscreen" && value != L"--fixture" && value != L"--long" && value != L"--mrt" && value != L"--uav" && value != L"--fixture-reconnect") {
            std::cerr << "Only own harness options: --hidden --fullscreen --fixture --long --mrt --uav --fixture-reconnect\n"; return 2;
        }
        arguments += L" " + value;
    }
    const auto directory = module_path().parent_path();
    const auto executable = directory / "CompanionOverlayHarness.exe", dll = directory / "CompanionOverlay.dll";
    if (!std::filesystem::is_regular_file(executable) || !std::filesystem::is_regular_file(dll)) return 3;
    auto command = L"\"" + executable.wstring() + L"\"" + arguments;
    STARTUPINFOW startup{sizeof(startup)}; PROCESS_INFORMATION child{};
    if (!CreateProcessW(executable.c_str(),command.data(),nullptr,nullptr,FALSE,0,nullptr,directory.c_str(),&startup,&child)) return 4;
    CloseHandle(child.hThread);
    WaitForInputIdle(child.hProcess,5000);
    // CreateProcess liefert direkt den eigenen Kindprozesshandle; kein fremdes OpenProcess.
    const bool injected = inject_own_child(child,dll);
    std::cout << "ownHarnessPid=" << child.dwProcessId << " injection=" << (injected ? "success" : "failed") << '\n';
    if (!injected) { TerminateProcess(child.hProcess,5); WaitForSingleObject(child.hProcess,5000); CloseHandle(child.hProcess); return 5; }
    const auto wait = WaitForSingleObject(child.hProcess,70000);
    DWORD code{}; GetExitCodeProcess(child.hProcess,&code); CloseHandle(child.hProcess);
    return wait == WAIT_OBJECT_0 ? static_cast<int>(code) : 6;
}
