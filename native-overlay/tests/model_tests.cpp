#include "model.h"
#include <fstream>
#include <functional>
#include <iostream>
#include <stdexcept>
using namespace companion::native_overlay;
namespace {
constexpr std::uint64_t now = 1791630000000ULL;
Json fixture;
void require(bool condition) { if (!condition) throw std::runtime_error("assertion failed"); }
Frame frame(const Model& model, std::uint64_t wall = now, std::uint64_t tick = 1000) { return model.frame(wall,tick,1280,720,0,0); }
void newer(Json& packet, std::uint64_t milliseconds) { packet["sequence"] = packet["sequence"].get<std::uint64_t>() + 1; packet["sentAtUnixMs"] = now + milliseconds; }
}
int main() {
    std::ifstream file("valid-snapshot.json"); file >> fixture;
    unsigned passed = 0;
    const auto test = [&](const char* name, const std::function<void()>& action) {
        try { action(); ++passed; std::cout << "PASS " << name << '\n'; }
        catch (const std::exception& error) { std::cerr << "FAIL " << name << ": " << error.what() << '\n'; std::exit(1); }
    };
    test("valid fixture draws S and neutral unknowns",[] {
        Model m; require(m.accept(fixture,now,1000)); const auto f = frame(m);
        require(f.badges.size() == 3 && f.badges[0].tier == "S" && f.badges[1].tier == "-" && f.markers.size() == 1);
        require(f.badges[0].rect.width == 164 && f.badges[0].rect.height == 36 && f.badges[0].rect.y == 208);
    });
    test("transport and evidence expire at 1200ms",[] {
        Model m; require(m.accept(fixture,now,1000)); require(frame(m,now + 1199,2199).badges.size() == 3);
        require(frame(m,now + 1200,2200).badges.empty() && frame(m,now + 1200,2200).markers.empty());
    });
    test("transport age reduces evidence lifetime",[] {
        Model m; require(m.accept(fixture,now + 400,1000)); require(frame(m,now + 1199,1799).badges.size() == 3);
        require(frame(m,now + 1200,1800).badges.empty());
    });
    test("same observation does not extend evidence",[] {
        auto p = fixture; Model m; require(m.accept(p,now,1000)); newer(p,1000); require(m.accept(p,now + 1000,2000));
        require(frame(m,now + 1200,2200).badges.empty() && frame(m,now + 1200,2200).markers.empty());
    });
    test("fresh observation renews only augment evidence",[] {
        auto p = fixture; Model m; require(m.accept(p,now,1000)); newer(p,1000); p["augmentSelection"]["observationSequence"] = 2;
        require(m.accept(p,now + 1000,2000)); const auto f = frame(m,now + 1300,2300); require(f.badges.size() == 3 && f.markers.empty());
    });
    test("same augment revision does not suppress new timer frame",[] {
        auto p = fixture; Model m; require(m.accept(p,now,1000)); newer(p,1000); p["minimapFrame"]["evidenceBinding"]["observedAtUnixMs"] = now + 1000;
        p["minimapFrame"]["markers"][0]["text"] = "1:22"; require(m.accept(p,now + 1000,2000));
        const auto f = frame(m,now + 1300,2300); require(f.badges.empty() && f.markers.size() == 1 && f.markers[0].text == "1:22");
    });
    test("master off clears badges and timers",[] {
        auto p = fixture; Model m; require(m.accept(p,now,1000)); newer(p,250); p["overlayControl"] = {{"enabled",false},{"revision",1}};
        require(m.accept(p,now + 250,1250)); const auto f = frame(m,now + 250,1250); require(f.badges.empty() && f.markers.empty() && !f.enabled);
    });
    test("off on blocks old generation",[] {
        auto p = fixture; Model m; require(m.accept(p,now,1000)); newer(p,250); p["overlayControl"] = {{"enabled",false},{"revision",1}};
        require(m.accept(p,now + 250,1250)); newer(p,500); p["overlayControl"] = {{"enabled",true},{"revision",2}};
        require(m.accept(p,now + 500,1500)); require(frame(m,now + 500,1500).badges.empty());
        newer(p,750); p["augmentSelection"]["generation"] = 2; p["augmentSelection"]["observationSequence"] = 2;
        require(m.accept(p,now + 750,1750)); require(frame(m,now + 750,1750).badges.size() == 3);
    });
    test("reconnect preserves off barrier within epoch",[] {
        auto p = fixture; Model m; require(m.accept(p,now,1000)); newer(p,250); p["overlayControl"] = {{"enabled",false},{"revision",1}};
        require(m.accept(p,now + 250,1250)); m.disconnect(); newer(p,500); p["sequence"] = 1; p["overlayControl"] = {{"enabled",true},{"revision",2}};
        require(m.accept(p,now + 500,1500)); require(frame(m,now + 500,1500).badges.empty());
    });
    test("backend epoch changes only across reconnect",[] {
        auto p = fixture; Model m; require(m.accept(p,now,1000)); newer(p,250); p["backendEpoch"] = "TEST-second-epoch";
        require(!m.accept(p,now + 250,1250)); require(frame(m).badges.empty()); m.disconnect(); p["sequence"] = 1;
        require(m.accept(p,now + 250,1250)); require(frame(m,now + 250,1250).badges.size() == 3);
    });
    test("duplicate packet cannot refresh transport",[] {
        Model m; require(m.accept(fixture,now,1000)); require(!m.accept(fixture,now + 250,1250)); require(frame(m).badges.empty());
    });
    test("old generation reply cannot replace selection",[] {
        auto p = fixture; p["augmentSelection"]["generation"] = 2; Model m; require(m.accept(p,now,1000)); newer(p,250); p["augmentSelection"]["generation"] = 1;
        require(m.accept(p,now + 250,1250)); require(frame(m,now + 250,1250).badges.empty());
    });
    test("old observation with newer revision rejected",[] {
        auto p = fixture; p["augmentSelection"]["observationSequence"] = 3; Model m; require(m.accept(p,now,1000)); newer(p,250);
        p["augmentSelection"]["observationSequence"] = 2; p["augmentSelection"]["revision"] = 9;
        require(m.accept(p,now + 250,1250)); require(frame(m,now + 250,1250).badges.empty());
    });
    test("identity change requires selection revision",[] {
        auto p = fixture; Model m; require(m.accept(p,now,1000)); newer(p,250); p["augmentSelection"]["observationSequence"] = 2;
        p["augmentSelection"]["choices"][0]["key"] = "2140"; require(m.accept(p,now + 250,1250)); require(frame(m,now + 250,1250).badges.empty());
    });
    test("conflicting control revision rejected",[] {
        auto p = fixture; Model m; require(m.accept(p,now,1000)); newer(p,250); p["overlayControl"]["enabled"] = false;
        require(!m.accept(p,now + 250,1250)); require(frame(m).badges.empty());
    });
    for (const auto* field : {"freshnessAgeMs","identityAgeMs","visibilityAgeMs"}) test(field,[field] {
        auto p = fixture; p["augmentSelection"][field] = 1200; Model m; require(m.accept(p,now,1000)); require(frame(m).badges.empty());
    });
    for (const auto* field : {"gameForeground","gameMinimized"}) test(field,[field] {
        auto p = fixture; p["augmentSelection"][field] = std::string(field) == "gameMinimized"; Model m; require(m.accept(p,now,1000)); require(frame(m).badges.empty());
    });
    test("overlapping cards rejected",[] {
        auto p = fixture; p["augmentSelection"]["choices"][1]["cardRectPx"]["x"] = 300; Model m; require(m.accept(p,now,1000)); require(frame(m).badges.empty());
    });
    test("wrong target geometry rejected at render",[] {
        Model m; require(m.accept(fixture,now,1000)); const auto f = m.frame(now,1000,1280,720,100,0); require(f.badges.empty() && f.markers.empty());
    });
    test("negative monitor origin and buffer scaling",[] {
        auto p = fixture; p["augmentSelection"]["geometry"]["gameClientRectPx"]["x"] = -1280;
        p["minimapFrame"]["evidenceBinding"]["gameClientRectPx"]["x"] = -1280; p["minimapFrame"]["markers"][0]["xPx"] = -120;
        Model m; require(m.accept(p,now,1000)); const auto f = m.frame(now,1000,640,360,-1280,0,1280,720);
        require(f.badges.size() == 3 && f.markers.size() == 1 && f.markers[0].x == 580 && f.markers[0].y == 310);
    });
    for (const auto& [key,value] : std::vector<std::pair<std::string,Json>>{{"championId",901},{"sourcePatch","16.19"},{"provider","other"},{"metadataSchema",2},
        {"sourceVariant","standard"},{"modeVariant","standard"},{"sourcePopulation","global"},{"scale","WR"},{"sourceUrl","https://example.com"},
        {"ttlSeconds",3601},{"sourceMaxAgeSeconds",172801},{"sourceGeneratedAtUnixSeconds",1791630001ULL},{"retrievedAtUnixSeconds",1791626400ULL},{"label","F"}}) {
        test(key.c_str(),[key,value] {
            auto p = fixture; p["augmentSelection"]["choices"][0]["rating"][key] = value; Model m; require(m.accept(p,now,1000));
            const auto f = frame(m); require(f.badges.size() == 3 && f.badges[0].tier == "-");
        });
    }
    test("source expiry is reevaluated while frame remains fresh",[] {
        auto p = fixture; p["augmentSelection"]["choices"][0]["rating"]["ttlSeconds"] = 1;
        Model m; require(m.accept(p,now,1000)); require(frame(m).badges[0].tier == "S"); require(frame(m,now + 1000,2000).badges[0].tier == "-");
    });
    test("explicit mode fallback allowed",[] {
        auto p = fixture; auto& r = p["augmentSelection"]["choices"][0]["rating"]; r["sourcePopulation"] = "mode"; r["scope"] = "mode"; r["championId"] = nullptr;
        r["sourceUrl"] = "https://data.v2.iesdev.com/api/v1/query_objects/prod/lol/aram_mayhem_augments";
        Model m; require(m.accept(p,now,1000)); require(frame(m).badges[0].tier == "S" && frame(m).badges[0].scope == "Allgemein");
    });
    test("null minimap clears independently",[] {
        auto p = fixture; Model m; require(m.accept(p,now,1000)); newer(p,250); p["minimapFrame"] = nullptr;
        require(m.accept(p,now + 250,1250)); require(frame(m,now + 250,1250).badges.size() == 3 && frame(m,now + 250,1250).markers.empty());
    });
    test("future evidence and invalid marker fail closed",[] {
        auto p = fixture; p["minimapFrame"]["evidenceBinding"]["observedAtUnixMs"] = now + 1; Model m; require(m.accept(p,now,1000)); require(frame(m).markers.empty());
        m.disconnect(); p = fixture; p["minimapFrame"]["markers"][0]["text"] = "bad\nline"; require(m.accept(p,now,1000)); require(frame(m).markers.empty());
    });
    test("future transport beyond skew rejected",[] {
        auto p = fixture; p["sentAtUnixMs"] = now + 101; Model m; require(!m.accept(p,now,1000));
    });
    test("timer text is limited to 16 Unicode codepoints",[] {
        auto p = fixture; p["minimapFrame"]["markers"][0]["text"] = "12345678901234567"; Model m; require(m.accept(p,now,1000)); require(frame(m).markers.empty());
        Model valid; p["minimapFrame"]["markers"][0]["text"] = "1234567890123456"; require(valid.accept(p,now,1000)); require(frame(valid).markers.size() == 1);
    });
    test("multibyte timer characters count once",[] {
        std::string label; for (unsigned i = 0; i < 16; ++i) label += "ü";
        require(marker_text(label)); require(!marker_text(label + "ü"));
    });
    test("Unicode C1 controls and malformed UTF8 rejected",[] {
        require(!marker_text(std::string("\xc2\x85"))); require(!marker_text(std::string("\xc0\x80"))); require(!marker_text(std::string("\xed\xa0\x80")));
    });
    test("oversize and malformed packets rejected",[] {
        Model m; require(!m.accept(std::string(65536,'x'),now,1000)); require(!m.accept(std::string("{bad"),now,1000));
        require(!m.accept(std::string(1000,'[') + std::string(1000,']'),now,1000));
    });
    test("disconnect removes every primitive",[] {
        Model m; require(m.accept(fixture,now,1000)); m.disconnect(); require(frame(m).badges.empty() && frame(m).markers.empty());
    });
    std::cout << passed << " native contract tests passed\n";
}
