#pragma once
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <limits>
#include <optional>
#include <string>
#include <vector>
#include "json.hpp"

namespace companion::native_overlay {
using Json = nlohmann::json;
constexpr std::size_t max_packet_bytes = 65536;
constexpr std::uint64_t evidence_ttl_ms = 1200;

inline std::string text(const Json& value, const char* key) {
    const auto it = value.find(key);
    return it != value.end() && it->is_string() ? it->get<std::string>() : "";
}
inline std::optional<std::uint64_t> integer(const Json& value, const char* key) {
    const auto it = value.find(key);
    if (it == value.end() || !it->is_number_integer() || (it->is_number_integer() && it->get<double>() < 0)) return {};
    const auto number = it->get<std::uint64_t>();
    return number <= 9007199254740991ULL ? std::optional(number) : std::nullopt;
}
inline double number(const Json& value, const char* key) {
    const auto it = value.find(key);
    return it != value.end() && it->is_number() ? it->get<double>() : std::numeric_limits<double>::quiet_NaN();
}
inline bool boolean(const Json& value, const char* key, bool expected) {
    const auto it = value.find(key);
    return it != value.end() && it->is_boolean() && it->get<bool>() == expected;
}
inline bool null_field(const Json& value, const char* key) {
    const auto it = value.find(key);
    return it != value.end() && it->is_null();
}
inline bool bounded_text(const std::string& value, std::size_t limit) {
    return !value.empty() && value.size() <= limit && std::none_of(value.begin(), value.end(), [](unsigned char c) { return c < 32 || c == 127; });
}
inline bool marker_text(const std::string& value) {
    if (value.empty() || value.size() > 64) return false;
    std::size_t offset = 0, count = 0;
    while (offset < value.size()) {
        const auto lead = static_cast<unsigned char>(value[offset++]);
        std::uint32_t point{}; unsigned following{}; std::uint32_t minimum{};
        if (lead < 0x80) point = lead;
        else if (lead >= 0xc2 && lead <= 0xdf) { point = lead & 0x1f; following = 1; minimum = 0x80; }
        else if (lead >= 0xe0 && lead <= 0xef) { point = lead & 0x0f; following = 2; minimum = 0x800; }
        else if (lead >= 0xf0 && lead <= 0xf4) { point = lead & 0x07; following = 3; minimum = 0x10000; }
        else return false;
        for (unsigned i = 0; i < following; ++i) {
            if (offset == value.size()) return false;
            const auto next = static_cast<unsigned char>(value[offset++]);
            if ((next & 0xc0) != 0x80) return false;
            point = (point << 6) | (next & 0x3f);
        }
        if (point < minimum || point > 0x10ffff || (point >= 0xd800 && point <= 0xdfff)
            || point < 0x20 || (point >= 0x7f && point <= 0x9f) || ++count > 16) return false;
    }
    return true;
}
inline std::string patch_series(const std::string& patch) {
    const auto first = patch.find('.');
    if (first == std::string::npos || first == 0 || first > 3) return {};
    const auto second = patch.find('.', first + 1);
    const auto end = second == std::string::npos ? patch.size() : second;
    if (end <= first + 1 || end - first - 1 > 3) return {};
    bool digit = false;
    for (const auto c : patch) {
        if (c == '.') { if (!digit) return {}; digit = false; }
        else if (c >= '0' && c <= '9') digit = true;
        else return {};
    }
    return digit ? patch.substr(0, end) : "";
}
struct Rect { double x{}, y{}, width{}, height{}; };
inline std::optional<Rect> rectangle(const Json& value) {
    if (!value.is_object()) return {};
    Rect r{number(value,"x"),number(value,"y"),number(value,"width"),number(value,"height")};
    if (!std::isfinite(r.x) || !std::isfinite(r.y) || !std::isfinite(r.width) || !std::isfinite(r.height)
        || std::abs(r.x) > 131072 || std::abs(r.y) > 131072 || r.width <= 0 || r.height <= 0 || r.width > 16384 || r.height > 16384) return {};
    return r;
}
inline bool source_matches(const Json& rating, const Json& selection, std::uint64_t now_ms) {
    if (!rating.is_object() || integer(rating,"metadataSchema") != 3 || text(rating,"provider") != "blitz.gg"
        || text(rating,"status") != "available" || text(rating,"mode") != text(selection,"mode")
        || text(rating,"applicability") != "base-only" || !null_field(rating,"modeVariant") || !null_field(rating,"sourceVariant")
        || text(rating,"scale") != "S/A/B/C/D" || !bounded_text(text(rating,"dataVersion"),1024)) return false;
    const auto mode = text(selection,"mode");
    if (mode != "arena" && mode != "mayhem") return false;
    const auto scope = text(rating,"scope");
    const bool champion = scope == "champion" || scope == "champion-base-only";
    const auto champion_id = integer(selection,"championId");
    if (champion ? (!champion_id || *champion_id == 0 || integer(rating,"championId") != champion_id || text(rating,"sourcePopulation") != "champion-mode")
                 : (scope != "mode" || text(rating,"sourcePopulation") != "mode" || !null_field(rating,"championId"))) return false;
    const auto source_patch = patch_series(text(rating,"sourcePatch"));
    const auto live_patch = text(selection,"gamePatch");
    if (source_patch.empty() || (!live_patch.empty() && patch_series(live_patch) != source_patch)) return false;
    const auto url = std::string("https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/")
        + (mode == "arena" ? "arena" : "aram_mayhem")
        + (champion ? "_champion?champion_id=" + std::to_string(*champion_id) : "_augments");
    if (text(rating,"sourceUrl") != url) return false;
    const auto generated = integer(rating,"sourceGeneratedAtUnixSeconds"), retrieved = integer(rating,"retrievedAtUnixSeconds"),
        evaluated = integer(rating,"evaluatedAtUnixSeconds"), ttl = integer(rating,"ttlSeconds"), max_age = integer(rating,"sourceMaxAgeSeconds");
    const double now = static_cast<double>(now_ms) / 1000.;
    return generated && retrieved && evaluated && ttl && max_age && *generated <= *retrieved && *retrieved <= *evaluated && *evaluated <= now
        && *ttl > 0 && *ttl <= 3600 && now - static_cast<double>(*retrieved) < *ttl
        && *max_age > 0 && *max_age <= 172800 && now - static_cast<double>(*generated) < *max_age;
}
struct Badge { Rect rect; std::string tier, scope; };
struct Marker { double x{}, y{}; std::string text; };
struct Frame { std::vector<Badge> badges; std::vector<Marker> markers; bool enabled{}; };

// The caller supplies the timestamps. Identical evidence cannot extend its deadline.
class Model {
public:
    void disconnect() { clear(); have_sequence_ = false; reconnecting_ = true; }
    bool accept(const std::string& line, std::uint64_t wall_ms, std::uint64_t tick_ms) {
        if (line.empty() || line.size() + 1 > max_packet_bytes) { clear(); return false; }
        unsigned depth{}; bool quoted = false, escaped = false;
        for (const auto c : line) {
            if (quoted) { if (escaped) escaped = false; else if (c == '\\') escaped = true; else if (c == '"') quoted = false; }
            else if (c == '"') quoted = true;
            else if (c == '[' || c == '{') { if (++depth > 64) { clear(); return false; } }
            else if (c == ']' || c == '}') { if (!depth) { clear(); return false; } --depth; }
        }
        const auto packet = Json::parse(line, nullptr, false);
        if (packet.is_discarded() || !packet.is_object()) { clear(); return false; }
        return accept(packet,wall_ms,tick_ms);
    }
    bool accept(const Json& packet, std::uint64_t wall_ms, std::uint64_t tick_ms) {
        const auto sent = integer(packet,"sentAtUnixMs"), sequence = integer(packet,"sequence");
        const auto epoch = text(packet,"backendEpoch");
        if (reconnecting_ && !epoch_.empty() && !epoch.empty() && epoch != epoch_) *this = Model{};
        if (integer(packet,"protocol") != 1 || text(packet,"type") != "snapshot" || !sent || !sequence || !bounded_text(epoch,128)
            || (*sent > wall_ms && *sent - wall_ms > 100) || (wall_ms > *sent && wall_ms - *sent >= evidence_ttl_ms)
            || (!epoch_.empty() && epoch != epoch_) || (have_sequence_ && *sequence <= sequence_)) { clear(); return false; }
        epoch_ = epoch; sequence_ = *sequence; have_sequence_ = true; reconnecting_ = false;
        const auto age = wall_ms > *sent ? wall_ms - *sent : 0;
        const auto control_it = packet.find("overlayControl");
        if (control_it == packet.end() || !control_it->is_object()) { clear(); return false; }
        const auto& control = *control_it;
        const auto revision = integer(control,"revision");
        const bool enabled = boolean(control,"enabled",true);
        if (!revision || (!enabled && !boolean(control,"enabled",false)) || (have_control_ && *revision < control_revision_)
            || (have_control_ && *revision == control_revision_ && enabled != enabled_)) { clear(); return false; }
        have_control_ = true; control_revision_ = *revision; enabled_ = enabled;
        transport_deadline_ = tick_ms + evidence_ttl_ms - age;
        const auto it = packet.find("augmentSelection");
        if (!enabled_) {
            blocked_generation_ = std::max(blocked_generation_,generation_);
            if (it != packet.end()) blocked_generation_ = std::max(blocked_generation_,integer(*it,"generation").value_or(generation_));
            clear(); return true;
        }
        if (it != packet.end() && it->is_object()) accept_selection(*it,age,tick_ms);
        else { selection_ = {}; selection_deadline_ = 0; }
        accept_markers(packet,age,wall_ms,tick_ms);
        return true;
    }
    Frame frame(std::uint64_t wall_ms, std::uint64_t tick_ms, double width, double height, double origin_x, double origin_y,
        double physical_width = 0, double physical_height = 0) const {
        Frame result; result.enabled = enabled_ && tick_ms < transport_deadline_;
        if (!result.enabled || width <= 0 || height <= 0) return result;
        if (physical_width <= 0) physical_width = width;
        if (physical_height <= 0) physical_height = height;
        const auto bound_to_window = [&](const Rect& rect) {
            return std::abs(rect.x - origin_x) <= 1 && std::abs(rect.y - origin_y) <= 1
                && std::abs(rect.width - physical_width) <= 1 && std::abs(rect.height - physical_height) <= 1;
        };
        if (tick_ms < selection_deadline_ && selection_.is_object()) {
            const auto& geometry = selection_.at("geometry");
            const auto cw = number(geometry,"captureWidthPx"), ch = number(geometry,"captureHeightPx");
            if (bound_to_window(*rectangle(geometry.at("gameClientRectPx")))) for (const auto& choice : selection_.at("choices")) {
                const auto r = rectangle(choice.at("cardRectPx"));
                if (!r) continue;
                const auto& rating = choice.at("rating");
                const auto label = text(rating,"label");
                const bool valid = number(choice,"identityConfidence") >= .99 && source_matches(rating,selection_,wall_ms)
                    && label.size() == 1 && std::string("SABCD").find(label) != std::string::npos;
                const auto badge_width = std::min(164.,r->width * width / cw - 16.);
                if (badge_width <= 24.) continue;
                result.badges.push_back({{(r->x + r->width / 2.) * width / cw - badge_width / 2.,r->y * height / ch + 8.,badge_width,36.},
                    valid ? label : "-",valid && text(rating,"scope") != "mode" ? "Champion" : valid ? "Allgemein" : "Ohne Daten"});
            }
        }
        if (tick_ms < marker_deadline_ && bound_to_window(marker_rect_)) {
            for (const auto& marker : markers_) {
                const auto x = (marker.x - origin_x) * width / physical_width, y = (marker.y - origin_y) * height / physical_height;
                if (x >= 0 && x < width && y >= 0 && y < height) result.markers.push_back({x,y,marker.text});
            }
        }
        return result;
    }
private:
    void clear() { selection_ = {}; selection_deadline_ = 0; markers_.clear(); marker_deadline_ = 0; transport_deadline_ = 0; }
    void accept_selection(const Json& selection, std::uint64_t age, std::uint64_t tick_ms) {
        const auto generation = integer(selection,"generation"), revision = integer(selection,"revision"), sequence = integer(selection,"observationSequence");
        if (integer(selection,"schemaVersion") != 1 || !generation || !revision || !sequence || *generation <= blocked_generation_
            || (have_selection_ && (*generation < generation_ || (*generation == generation_ && (*revision < selection_revision_ || *sequence < observation_sequence_))))) {
            selection_ = {}; selection_deadline_ = 0; return;
        }
        const bool same_evidence = have_selection_ && *generation == generation_ && *sequence == observation_sequence_;
        const bool changed_session = have_selection_ && *generation == generation_ && selection_.is_object() && !selection_.empty()
            && (text(selection,"matchSessionId") != text(selection_,"matchSessionId") || integer(selection,"championId") != integer(selection_,"championId")
                || text(selection,"mode") != text(selection_,"mode") || text(selection,"modeVariant") != text(selection_,"modeVariant"));
        const bool changed_without_revision = have_selection_ && *generation == generation_ && *revision == selection_revision_
            && selection_.is_object() && selection_.contains("choices") && selection.contains("choices") && selection["choices"] != selection_["choices"];
        const auto previous_deadline = selection_deadline_;
        have_selection_ = true; generation_ = *generation; selection_revision_ = *revision; observation_sequence_ = *sequence;
        selection_ = {}; selection_deadline_ = 0;
        const auto fresh = integer(selection,"freshnessAgeMs"), visible = integer(selection,"visibilityAgeMs"), identity = integer(selection,"identityAgeMs"), ttl = integer(selection,"evidenceTtlMs");
        const auto mode = text(selection,"mode");
        if (changed_session || changed_without_revision || (mode != "arena" && mode != "mayhem") || !integer(selection,"championId").value_or(0)
            || (!null_field(selection,"modeVariant") && !bounded_text(text(selection,"modeVariant"),128))
            || !bounded_text(text(selection,"matchSessionId"),256) || !bounded_text(text(selection,"offerId"),256)
            || text(selection,"phase") != "pending_visible" || text(selection,"dialogVisibility") != "visible"
            || !boolean(selection,"gameForeground",true) || !boolean(selection,"gameMinimized",false)
            || !fresh || !visible || !identity || !ttl || *ttl == 0 || *ttl > evidence_ttl_ms) return;
        const auto geometry_it = selection.find("geometry"), choices_it = selection.find("choices");
        if (geometry_it == selection.end() || !geometry_it->is_object() || choices_it == selection.end() || !choices_it->is_array() || choices_it->size() != 3) return;
        const auto& geometry = *geometry_it;
        const auto cw = integer(geometry,"captureWidthPx"), ch = integer(geometry,"captureHeightPx");
        if (!cw || !ch || *cw == 0 || *ch == 0 || *cw > 16384 || *ch > 16384 || text(geometry,"coordinateSpace") != "capture_px"
            || !geometry.contains("gameClientRectPx") || !rectangle(geometry["gameClientRectPx"])) return;
        double right = 0;
        std::size_t slot = 0;
        for (const auto& choice : *choices_it) {
            if (!choice.is_object() || integer(choice,"slot") != slot++ || !bounded_text(text(choice,"key"),256)
                || !bounded_text(text(choice,"localizedName"),512) || !std::isfinite(number(choice,"identityConfidence"))
                || number(choice,"identityConfidence") < 0 || number(choice,"identityConfidence") > 1
                || !choice.contains("cardRectPx") || !choice.contains("rating")) return;
            const auto rect = rectangle(choice["cardRectPx"]);
            if (!rect || rect->x < right || rect->y < 0 || rect->x + rect->width > *cw || rect->y + rect->height > *ch) return;
            right = rect->x + rect->width;
        }
        const auto evidence_age = std::max({*fresh,*visible,*identity});
        if (evidence_age >= *ttl || age >= *ttl - evidence_age) return;
        selection_deadline_ = tick_ms + *ttl - evidence_age - age;
        if (same_evidence) selection_deadline_ = std::min(selection_deadline_,previous_deadline);
        selection_ = selection;
    }
    void accept_markers(const Json& packet, std::uint64_t age, std::uint64_t wall_ms, std::uint64_t tick_ms) {
        const auto previous_deadline = marker_deadline_;
        markers_.clear(); marker_deadline_ = 0;
        const auto it = packet.find("minimapFrame");
        if (it == packet.end() || !it->is_object()) return;
        const auto& value = *it;
        const auto binding_it = value.find("evidenceBinding"), markers_it = value.find("markers");
        if (binding_it == value.end() || !binding_it->is_object() || markers_it == value.end() || !markers_it->is_array() || markers_it->size() > 32
            || integer(value,"ttlMs") != evidence_ttl_ms) return;
        const auto& binding = *binding_it;
        const auto observed = integer(binding,"observedAtUnixMs"), game = integer(binding,"gameId");
        const auto session = text(binding,"sessionKey");
        if (!observed || *observed > wall_ms || wall_ms - *observed >= evidence_ttl_ms || !game || *game == 0 || !bounded_text(session,256)
            || !binding.contains("gameClientRectPx") || !rectangle(binding["gameClientRectPx"])) return;
        const bool same = marker_observed_ == *observed && marker_game_ == *game && marker_session_ == session;
        marker_observed_ = *observed; marker_game_ = *game; marker_session_ = session;
        const auto rect = *rectangle(binding["gameClientRectPx"]);
        marker_rect_ = rect;
        for (const auto& marker : *markers_it) {
            const auto x = number(marker,"xPx"), y = number(marker,"yPx");
            const auto remaining = integer(marker,"remainingSeconds");
            const auto source = text(marker,"source"), kind = text(marker,"kind"), label = text(marker,"text");
            if (!std::isfinite(x) || !std::isfinite(y) || x < rect.x || x >= rect.x + rect.width || y < rect.y || y >= rect.y + rect.height
                || !remaining || *remaining > 86400 || !marker_text(label) || (source != "live" && source != "manual")
                || (kind != "jungle" && kind != "heal" && kind != "dragon" && kind != "baron" && kind != "inhibitor")) { markers_.clear(); return; }
            markers_.push_back({x,y,label});
        }
        // observedAt is already an absolute evidence time. Never add the transport age a second time.
        (void)age;
        marker_deadline_ = tick_ms + evidence_ttl_ms - (wall_ms - *observed);
        if (same) marker_deadline_ = std::min(marker_deadline_,previous_deadline);
    }
    std::string epoch_, marker_session_;
    bool have_sequence_{}, have_control_{}, enabled_{}, have_selection_{}, reconnecting_{true};
    std::uint64_t sequence_{}, control_revision_{}, transport_deadline_{}, blocked_generation_{}, generation_{}, selection_revision_{}, observation_sequence_{}, selection_deadline_{};
    std::uint64_t marker_observed_{}, marker_game_{}, marker_deadline_{};
    Json selection_;
    Rect marker_rect_;
    std::vector<Marker> markers_;
};
}
