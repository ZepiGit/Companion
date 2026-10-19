#pragma once
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <sddl.h>
#include <shellapi.h>
#include <chrono>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <mutex>
#include <string>
#include <vector>

namespace companion::native_overlay {
inline std::uint64_t wall_ms() {
    return static_cast<std::uint64_t>(std::chrono::duration_cast<std::chrono::milliseconds>(std::chrono::system_clock::now().time_since_epoch()).count());
}
inline std::uint64_t tick_ms() { return GetTickCount64(); }
inline std::filesystem::path module_path(HMODULE module = nullptr) {
    std::vector<wchar_t> buffer(32768);
    const auto size = GetModuleFileNameW(module,buffer.data(),static_cast<DWORD>(buffer.size()));
    return size && size < buffer.size() ? std::filesystem::path(std::wstring(buffer.data(),size)) : std::filesystem::path{};
}
inline bool has_argument(const wchar_t* argument) {
    int count{}; auto values = CommandLineToArgvW(GetCommandLineW(),&count);
    bool found = false;
    if (values) { for (int i = 1; i < count; ++i) if (std::wstring(values[i]) == argument) found = true; LocalFree(values); }
    return found;
}
inline std::wstring current_user_sid() {
    HANDLE token{};
    if (!OpenProcessToken(GetCurrentProcess(),TOKEN_QUERY,&token)) return {};
    DWORD size{};
    GetTokenInformation(token,TokenUser,nullptr,0,&size);
    std::vector<unsigned char> buffer(size);
    const bool read = size && GetTokenInformation(token,TokenUser,buffer.data(),size,&size);
    CloseHandle(token);
    if (!read) return {};
    wchar_t* sid{};
    if (!ConvertSidToStringSidW(reinterpret_cast<TOKEN_USER*>(buffer.data())->User.Sid,&sid)) return {};
    const std::wstring result(sid); LocalFree(sid); return result;
}
inline std::wstring pipe_name(bool fixture = false) {
    const auto sid = current_user_sid();
    if (sid.empty()) return {};
    auto name = L"\\\\.\\pipe\\LoLCompanion.NativeOverlay." + sid;
    if (fixture) name += L".Harness." + std::to_wstring(GetCurrentProcessId());
    return name;
}
inline void diagnostic(const std::string& message) {
    static std::mutex mutex;
    const std::lock_guard guard(mutex);
    std::ofstream log(module_path().parent_path() / "native-overlay.log",std::ios::app);
    log << wall_ms() << " pid=" << GetCurrentProcessId() << " " << message << '\n';
    OutputDebugStringA(("CompanionNative: " + message + "\n").c_str());
}
}
