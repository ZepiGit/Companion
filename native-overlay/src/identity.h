#pragma once
#include "platform.h"
#include <bcrypt.h>
#include <array>
#include <algorithm>
#include <optional>
#include <cstdint>

namespace companion::native_overlay {
constexpr std::uint32_t bootstrap_magic = 0x434f4c4e;
// Dokumentierte CreateRemoteThread-Anfangsrechte. VM_READ ist nur das benötigte
// Rechtebit; dieser Code ruft ReadProcessMemory nicht auf.
constexpr DWORD native_injection_access = PROCESS_CREATE_THREAD | PROCESS_QUERY_INFORMATION
    | PROCESS_VM_OPERATION | PROCESS_VM_WRITE | PROCESS_VM_READ | SYNCHRONIZE;
enum class TargetKind : std::uint32_t { Harness = 1, League = 2 };
struct ImageIdentity {
    std::uint64_t volume{};
    std::array<unsigned char,16> file_id{};
    std::array<unsigned char,32> sha256{};
    bool operator==(const ImageIdentity&) const = default;
};
struct Bootstrap {
    std::uint32_t magic{bootstrap_magic}, version{1}, size{sizeof(Bootstrap)}, process_id{};
    TargetKind kind{TargetKind::Harness};
    std::uint32_t fixture{};
    std::uint64_t created_at{};
    std::uint64_t window{};
    ImageIdentity image;
};
inline std::uint64_t process_creation_time(HANDLE process) {
    FILETIME created{}, exited{}, kernel{}, user{};
    if (!GetProcessTimes(process,&created,&exited,&kernel,&user)) return 0;
    return (static_cast<std::uint64_t>(created.dwHighDateTime) << 32) | created.dwLowDateTime;
}
inline std::optional<ImageIdentity> image_identity(const std::filesystem::path& path) {
    const auto file = CreateFileW(path.c_str(),GENERIC_READ,FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,nullptr,OPEN_EXISTING,FILE_ATTRIBUTE_NORMAL,nullptr);
    if (file == INVALID_HANDLE_VALUE) return {};
    FILE_ID_INFO info{};
    ImageIdentity result;
    bool okay = GetFileInformationByHandleEx(file,FileIdInfo,&info,sizeof(info));
    if (okay) { result.volume = info.VolumeSerialNumber; std::copy(std::begin(info.FileId.Identifier),std::end(info.FileId.Identifier),result.file_id.begin()); }
    BCRYPT_ALG_HANDLE algorithm{}; BCRYPT_HASH_HANDLE hash{};
    DWORD size{}, returned{};
    okay = okay && BCryptOpenAlgorithmProvider(&algorithm,BCRYPT_SHA256_ALGORITHM,nullptr,0) >= 0
        && BCryptGetProperty(algorithm,BCRYPT_OBJECT_LENGTH,reinterpret_cast<PUCHAR>(&size),sizeof(size),&returned,0) >= 0;
    std::vector<unsigned char> object(size), buffer(65536);
    okay = okay && BCryptCreateHash(algorithm,&hash,object.data(),size,nullptr,0,0) >= 0;
    DWORD read{};
    while (okay) {
        if (!ReadFile(file,buffer.data(),static_cast<DWORD>(buffer.size()),&read,nullptr)) { okay = false; break; }
        if (!read) break;
        okay = BCryptHashData(hash,buffer.data(),read,0) >= 0;
    }
    if (okay) okay = BCryptFinishHash(hash,result.sha256.data(),static_cast<ULONG>(result.sha256.size()),0) >= 0;
    if (hash) BCryptDestroyHash(hash);
    if (algorithm) BCryptCloseAlgorithmProvider(algorithm,0);
    CloseHandle(file);
    return okay ? std::optional(result) : std::nullopt;
}
inline std::optional<std::array<unsigned char,32>> parse_sha256(const std::wstring& value) {
    if (value.size() != 64) return {};
    const auto nibble = [](wchar_t c) -> int { if (c >= L'0' && c <= L'9') return c - L'0'; if (c >= L'a' && c <= L'f') return c - L'a' + 10; if (c >= L'A' && c <= L'F') return c - L'A' + 10; return -1; };
    std::array<unsigned char,32> result{};
    for (std::size_t i = 0; i < result.size(); ++i) { const auto a = nibble(value[i * 2]), b = nibble(value[i * 2 + 1]); if (a < 0 || b < 0) return {}; result[i] = static_cast<unsigned char>((a << 4) | b); }
    return result;
}
inline bool target_basename_allowed(const std::filesystem::path& image, TargetKind kind) {
    if (kind == TargetKind::Harness) return image.filename() == L"CompanionOverlayHarness.exe";
    return kind == TargetKind::League && _wcsicmp(image.filename().c_str(),L"League of Legends.exe") == 0
        && _wcsicmp(image.parent_path().filename().c_str(),L"Game") == 0;
}
}
