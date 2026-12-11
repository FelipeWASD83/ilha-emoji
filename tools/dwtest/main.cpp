// dwtest: draws and checks text with DirectWrite + Direct2D, using font files
// loaded straight from disk (never installed in Windows). Started in
// ilha-emoji/amostra/dwrite-test; this copy adds the check modes, the COLRv0-only
// path, font lists and multi-file collections.
//
// Usage: dwtest.exe <jobs.tsv>
// One job per line, tab separated:
//   out  width  height  bg  fg  fontfiles  emojiFamily  sizePx  mode  x  y  text  [self]
// bg: "none" (transparent) or RRGGBB.  fg: RRGGBB.
// fontfiles: "-" for the system collection, else font paths joined by '|'
//            (an in-process collection: nothing is registered with Windows).
// emojiFamily: the family emoji code points fall back to (body text is Segoe UI).
// self: the 13th column "self" sets the whole text in emojiFamily with NO font
//       fallback at all, so a character the font lacks shows as .notdef.
// text: "\n" makes a new line.
// mode:
//   layout   ID2D1DeviceContext::DrawTextLayout with ENABLE_COLOR_FONT, the path
//            an ordinary Direct2D app takes.
//   v1       own renderer: TranslateColorGlyphRun at the context's paint feature
//            level, DrawPaintGlyphRun for COLRv1, the matching call for the rest.
//   v0       own renderer asking only for the formats an app that predates COLRv1
//            asks for (no paint trees): what such apps draw.
//   check1 / check0
//            text is a file, one sequence per line as hex code points. Each line is
//            laid out alone (with "self") and must give exactly one visible glyph,
//            in colour (v1 or v0 formats), with no .notdef. The report goes to out.
// stdout, one line per job: out path, then what was seen (formats, fonts, notdef).

#define NOMINMAX
#include <windows.h>
#include <d2d1_3.h>
#include <d3d11.h>
#include <dwrite_3.h>
#include <wincodec.h>
#include <wrl/client.h>

#include <cstdio>
#include <fstream>
#include <set>
#include <sstream>
#include <string>
#include <vector>

using Microsoft::WRL::ComPtr;

#define CHECK(expr)                                                              \
    do {                                                                         \
        HRESULT hr_ = (expr);                                                    \
        if (FAILED(hr_)) {                                                       \
            fprintf(stderr, "FAILED 0x%08lx at %s:%d: %s\n", (unsigned long)hr_, \
                    __FILE__, __LINE__, #expr);                                  \
            throw hr_;                                                           \
        }                                                                        \
    } while (0)

static std::wstring Widen(const std::string& s) {
    if (s.empty()) return {};
    int n = MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), nullptr, 0);
    std::wstring w(n, L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s.data(), (int)s.size(), w.data(), n);
    return w;
}

static std::string Narrow(const std::wstring& w) {
    if (w.empty()) return {};
    int n = WideCharToMultiByte(CP_UTF8, 0, w.data(), (int)w.size(), nullptr, 0, nullptr, nullptr);
    std::string s(n, '\0');
    WideCharToMultiByte(CP_UTF8, 0, w.data(), (int)w.size(), s.data(), n, nullptr, nullptr);
    return s;
}

static D2D1_COLOR_F Hex(const std::string& h, float a = 1.f) {
    unsigned v = std::stoul(h, nullptr, 16);
    return D2D1::ColorF(((v >> 16) & 255) / 255.f, ((v >> 8) & 255) / 255.f, (v & 255) / 255.f, a);
}

static std::string FormatName(DWRITE_GLYPH_IMAGE_FORMATS f) {
    // COLRv0 layers come back as TRUETYPE|COLR (or CFF|COLR)
    if ((f & DWRITE_GLYPH_IMAGE_FORMATS_COLR) && !(f & DWRITE_GLYPH_IMAGE_FORMATS_COLR_PAINT_TREE)) return "colr0";
    switch (f) {
        case DWRITE_GLYPH_IMAGE_FORMATS_TRUETYPE: return "truetype";
        case DWRITE_GLYPH_IMAGE_FORMATS_CFF: return "cff";
        case DWRITE_GLYPH_IMAGE_FORMATS_COLR: return "colr0";
        case DWRITE_GLYPH_IMAGE_FORMATS_SVG: return "svg";
        case DWRITE_GLYPH_IMAGE_FORMATS_PNG: return "png";
        case DWRITE_GLYPH_IMAGE_FORMATS_JPEG: return "jpeg";
        case DWRITE_GLYPH_IMAGE_FORMATS_TIFF: return "tiff";
        case DWRITE_GLYPH_IMAGE_FORMATS_PREMULTIPLIED_B8G8R8A8: return "bgra";
        case DWRITE_GLYPH_IMAGE_FORMATS_COLR_PAINT_TREE: return "colr1-paint";
        case DWRITE_GLYPH_IMAGE_FORMATS_NONE: return "none(colr0 layer)";
        default: return "fmt" + std::to_string(int(f));
    }
}

static const DWRITE_GLYPH_IMAGE_FORMATS kAllFormats =
    DWRITE_GLYPH_IMAGE_FORMATS_TRUETYPE | DWRITE_GLYPH_IMAGE_FORMATS_CFF |
    DWRITE_GLYPH_IMAGE_FORMATS_COLR | DWRITE_GLYPH_IMAGE_FORMATS_SVG |
    DWRITE_GLYPH_IMAGE_FORMATS_PNG | DWRITE_GLYPH_IMAGE_FORMATS_JPEG |
    DWRITE_GLYPH_IMAGE_FORMATS_TIFF | DWRITE_GLYPH_IMAGE_FORMATS_PREMULTIPLIED_B8G8R8A8 |
    DWRITE_GLYPH_IMAGE_FORMATS_COLR_PAINT_TREE;
// what an app written before COLRv1 asks for
static const DWRITE_GLYPH_IMAGE_FORMATS kOldFormats =
    DWRITE_GLYPH_IMAGE_FORMATS_TRUETYPE | DWRITE_GLYPH_IMAGE_FORMATS_CFF |
    DWRITE_GLYPH_IMAGE_FORMATS_COLR | DWRITE_GLYPH_IMAGE_FORMATS_SVG |
    DWRITE_GLYPH_IMAGE_FORMATS_PNG | DWRITE_GLYPH_IMAGE_FORMATS_JPEG |
    DWRITE_GLYPH_IMAGE_FORMATS_TIFF | DWRITE_GLYPH_IMAGE_FORMATS_PREMULTIPLIED_B8G8R8A8;

struct Gfx {
    ComPtr<IDWriteFactory8> dw;
    ComPtr<ID2D1Factory8> d2d;
    ComPtr<ID2D1Device7> device;
    ComPtr<ID2D1DeviceContext7> dc;
    ComPtr<IWICImagingFactory> wic;
    DWRITE_PAINT_FEATURE_LEVEL paintLevel = DWRITE_PAINT_FEATURE_LEVEL_NONE;

    void Init() {
        CHECK(DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED, __uuidof(IDWriteFactory8),
                                  reinterpret_cast<IUnknown**>(dw.GetAddressOf())));
        D2D1_FACTORY_OPTIONS opts{};
        CHECK(D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, __uuidof(ID2D1Factory8), &opts,
                                reinterpret_cast<void**>(d2d.GetAddressOf())));
        // WARP: software rasteriser, keeps the dedicated GPU out of a pure
        // image test and makes the output deterministic.
        ComPtr<ID3D11Device> d3d;
        CHECK(D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_WARP, nullptr,
                                D3D11_CREATE_DEVICE_BGRA_SUPPORT, nullptr, 0, D3D11_SDK_VERSION,
                                &d3d, nullptr, nullptr));
        ComPtr<IDXGIDevice> dxgi;
        CHECK(d3d.As(&dxgi));
        CHECK(d2d->CreateDevice(dxgi.Get(), &device));
        CHECK(device->CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE, &dc));
        paintLevel = dc->GetPaintFeatureLevel();
        CHECK(CoCreateInstance(CLSID_WICImagingFactory, nullptr, CLSCTX_INPROC_SERVER,
                               IID_PPV_ARGS(&wic)));
    }
};

static std::string FamilyOf(IDWriteFontFace* face) {
    ComPtr<IDWriteFontFace3> f3;
    if (FAILED(face->QueryInterface(IID_PPV_ARGS(&f3)))) return "?";
    ComPtr<IDWriteLocalizedStrings> names;
    if (FAILED(f3->GetFamilyNames(&names)) || names->GetCount() == 0) return "?";
    UINT32 len = 0;
    names->GetStringLength(0, &len);
    std::wstring s(len + 1, L'\0');
    names->GetString(0, s.data(), len + 1);
    s.resize(len);
    return Narrow(s);
}

struct Stats {
    std::set<std::string> seen;   // formats and fonts
    int notdef = 0;               // .notdef glyphs drawn
    int visible = 0;              // glyphs with an advance
    int colorRuns = 0;            // runs DirectWrite gave colour for
    int monoVisible = 0;          // visible glyphs drawn without colour
};

// Text renderer that does the color-glyph work itself, so the formats that
// DirectWrite produces are visible. draw=false only counts (check modes).
class ColorRenderer : public IDWriteTextRenderer {
   public:
    ColorRenderer(Gfx& g, ID2D1Brush* fg, Stats& st, DWRITE_GLYPH_IMAGE_FORMATS formats,
                  DWRITE_PAINT_FEATURE_LEVEL level, bool draw)
        : g_(g), fg_(fg), st_(st), formats_(formats), level_(level), draw_(draw) {}

    IFACEMETHODIMP QueryInterface(REFIID riid, void** ppv) override {
        if (riid == __uuidof(IUnknown) || riid == __uuidof(IDWritePixelSnapping) ||
            riid == __uuidof(IDWriteTextRenderer)) {
            *ppv = static_cast<IDWriteTextRenderer*>(this);
            return S_OK;
        }
        *ppv = nullptr;
        return E_NOINTERFACE;
    }
    IFACEMETHODIMP_(ULONG) AddRef() override { return 1; }
    IFACEMETHODIMP_(ULONG) Release() override { return 1; }
    IFACEMETHODIMP IsPixelSnappingDisabled(void*, BOOL* disabled) override {
        *disabled = FALSE;
        return S_OK;
    }
    IFACEMETHODIMP GetCurrentTransform(void*, DWRITE_MATRIX* m) override {
        g_.dc->GetTransform(reinterpret_cast<D2D1_MATRIX_3X2_F*>(m));
        return S_OK;
    }
    IFACEMETHODIMP GetPixelsPerDip(void*, FLOAT* p) override {
        *p = 1.f;
        return S_OK;
    }
    IFACEMETHODIMP DrawUnderline(void*, FLOAT, FLOAT, DWRITE_UNDERLINE const*, IUnknown*) override {
        return S_OK;
    }
    IFACEMETHODIMP DrawStrikethrough(void*, FLOAT, FLOAT, DWRITE_STRIKETHROUGH const*,
                                     IUnknown*) override {
        return S_OK;
    }
    IFACEMETHODIMP DrawInlineObject(void*, FLOAT, FLOAT, IDWriteInlineObject*, BOOL, BOOL,
                                    IUnknown*) override {
        return S_OK;
    }

    IFACEMETHODIMP DrawGlyphRun(void*, FLOAT x, FLOAT y, DWRITE_MEASURING_MODE mm,
                                DWRITE_GLYPH_RUN const* run, DWRITE_GLYPH_RUN_DESCRIPTION const* desc,
                                IUnknown*) override {
        st_.seen.insert("font:" + FamilyOf(run->fontFace));
        int vis = 0;
        for (UINT32 i = 0; i < run->glyphCount; ++i) {
            if (run->glyphIndices[i] == 0) st_.notdef++;
            if (run->glyphAdvances && run->glyphAdvances[i] > 0.01f) vis++;
        }
        st_.visible += vis;
        DWRITE_MATRIX world{};
        GetCurrentTransform(nullptr, &world);
        ComPtr<IDWriteColorGlyphRunEnumerator1> e;
        HRESULT hr = g_.dw->TranslateColorGlyphRun(D2D1::Point2F(x, y), run, desc, formats_,
                                                   level_, mm, &world, 0, &e);
        if (hr == DWRITE_E_NOCOLOR) {
            st_.seen.insert("mono");
            st_.monoVisible += vis;
            if (draw_) g_.dc->DrawGlyphRun(D2D1::Point2F(x, y), run, fg_, mm);
            return S_OK;
        }
        if (FAILED(hr)) return hr;
        st_.colorRuns++;
        BOOL has = FALSE;
        while (SUCCEEDED(e->MoveNext(&has)) && has) {
            DWRITE_COLOR_GLYPH_RUN1 const* c = nullptr;
            if (FAILED(e->GetCurrentRun(&c))) break;
            const auto o = D2D1::Point2F(c->baselineOriginX, c->baselineOriginY);
            st_.seen.insert(FormatName(c->glyphImageFormat));
            if (!draw_) continue;
            switch (c->glyphImageFormat) {
                case DWRITE_GLYPH_IMAGE_FORMATS_COLR_PAINT_TREE:
                    g_.dc->DrawPaintGlyphRun(o, &c->glyphRun, fg_, 0, c->measuringMode);
                    break;
                case DWRITE_GLYPH_IMAGE_FORMATS_COLR: {
                    if (c->paletteIndex == 0xFFFF) {
                        g_.dc->DrawGlyphRun(o, &c->glyphRun, fg_, c->measuringMode);
                    } else {
                        ComPtr<ID2D1SolidColorBrush> b;
                        g_.dc->CreateSolidColorBrush(c->runColor, &b);
                        g_.dc->DrawGlyphRun(o, &c->glyphRun, b.Get(), c->measuringMode);
                    }
                    break;
                }
                case DWRITE_GLYPH_IMAGE_FORMATS_SVG:
                    g_.dc->DrawSvgGlyphRun(o, &c->glyphRun, fg_, nullptr, 0, c->measuringMode);
                    break;
                case DWRITE_GLYPH_IMAGE_FORMATS_PNG:
                case DWRITE_GLYPH_IMAGE_FORMATS_JPEG:
                case DWRITE_GLYPH_IMAGE_FORMATS_TIFF:
                case DWRITE_GLYPH_IMAGE_FORMATS_PREMULTIPLIED_B8G8R8A8:
                    g_.dc->DrawColorBitmapGlyphRun(c->glyphImageFormat, o, &c->glyphRun,
                                                   c->measuringMode);
                    break;
                default:
                    g_.dc->DrawGlyphRun(o, &c->glyphRun, fg_, c->measuringMode);
                    break;
            }
        }
        return S_OK;
    }

   private:
    Gfx& g_;
    ID2D1Brush* fg_;
    Stats& st_;
    DWRITE_GLYPH_IMAGE_FORMATS formats_;
    DWRITE_PAINT_FEATURE_LEVEL level_;
    bool draw_;
};

static std::vector<std::wstring> SplitW(const std::wstring& s, wchar_t sep) {
    std::vector<std::wstring> out;
    std::wstring cur;
    for (wchar_t c : s) {
        if (c == sep) {
            out.push_back(cur);
            cur.clear();
        } else {
            cur += c;
        }
    }
    out.push_back(cur);
    return out;
}

static ComPtr<IDWriteFontCollection1> LoadCollection(Gfx& g, const std::wstring& files) {
    ComPtr<IDWriteFontCollection1> coll;
    if (files == L"-") {
        CHECK(g.dw->GetSystemFontCollection(FALSE, &coll, FALSE));
        return coll;
    }
    ComPtr<IDWriteFontSetBuilder1> b;
    CHECK(g.dw->CreateFontSetBuilder(&b));
    for (auto& file : SplitW(files, L'|')) {
        ComPtr<IDWriteFontFile> ff;
        CHECK(g.dw->CreateFontFileReference(file.c_str(), nullptr, &ff));
        CHECK(b->AddFontFile(ff.Get()));
    }
    ComPtr<IDWriteFontSet> set;
    CHECK(b->CreateFontSet(&set));
    CHECK(g.dw->CreateFontCollectionFromFontSet(set.Get(), &coll));
    return coll;
}

static void SavePng(Gfx& g, ID2D1Bitmap1* target, UINT w, UINT h, const std::wstring& path) {
    ComPtr<ID2D1Bitmap1> cpu;
    D2D1_BITMAP_PROPERTIES1 p = D2D1::BitmapProperties1(
        D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED));
    CHECK(g.dc->CreateBitmap(D2D1::SizeU(w, h), nullptr, 0, &p, &cpu));
    CHECK(cpu->CopyFromBitmap(nullptr, target, nullptr));
    D2D1_MAPPED_RECT m{};
    CHECK(cpu->Map(D2D1_MAP_OPTIONS_READ, &m));
    std::vector<BYTE> px(size_t(w) * h * 4);
    for (UINT yy = 0; yy < h; ++yy) {
        const BYTE* src = m.bits + size_t(yy) * m.pitch;
        BYTE* dst = px.data() + size_t(yy) * w * 4;
        for (UINT xx = 0; xx < w; ++xx) {
            BYTE a = src[xx * 4 + 3];
            for (int c = 0; c < 3; ++c) {
                BYTE v = src[xx * 4 + c];
                dst[xx * 4 + c] = a ? BYTE(std::min(255, (v * 255 + a / 2) / a)) : 0;
            }
            dst[xx * 4 + 3] = a;
        }
    }
    cpu->Unmap();

    ComPtr<IWICStream> stream;
    CHECK(g.wic->CreateStream(&stream));
    CHECK(stream->InitializeFromFilename(path.c_str(), GENERIC_WRITE));
    ComPtr<IWICBitmapEncoder> enc;
    CHECK(g.wic->CreateEncoder(GUID_ContainerFormatPng, nullptr, &enc));
    CHECK(enc->Initialize(stream.Get(), WICBitmapEncoderNoCache));
    ComPtr<IWICBitmapFrameEncode> frame;
    CHECK(enc->CreateNewFrame(&frame, nullptr));
    CHECK(frame->Initialize(nullptr));
    CHECK(frame->SetSize(w, h));
    WICPixelFormatGUID fmt = GUID_WICPixelFormat32bppBGRA;
    CHECK(frame->SetPixelFormat(&fmt));
    CHECK(frame->WritePixels(h, w * 4, UINT(px.size()), px.data()));
    CHECK(frame->Commit());
    CHECK(enc->Commit());
}

static std::vector<std::string> Split(const std::string& line) {
    std::vector<std::string> out;
    std::stringstream ss(line);
    std::string cell;
    while (std::getline(ss, cell, '\t')) out.push_back(cell);
    return out;
}

static std::wstring Unescape(const std::wstring& s) {
    std::wstring out;
    for (size_t i = 0; i < s.size(); ++i) {
        if (s[i] == L'\\' && i + 1 < s.size() && s[i + 1] == L'n') {
            out += L'\n';
            ++i;
        } else {
            out += s[i];
        }
    }
    return out;
}

static std::wstring FromCodepoints(const std::string& hex) {
    std::wstring out;
    std::stringstream ss(hex);
    std::string tok;
    while (ss >> tok) {
        unsigned cp = std::stoul(tok, nullptr, 16);
        if (cp >= 0x10000) {
            cp -= 0x10000;
            out += wchar_t(0xD800 + (cp >> 10));
            out += wchar_t(0xDC00 + (cp & 0x3FF));
        } else {
            out += wchar_t(cp);
        }
    }
    return out;
}

static ComPtr<IDWriteTextFormat1> MakeFormat(Gfx& g, IDWriteFontCollection1* coll,
                                             const std::wstring& family, float size, bool self) {
    ComPtr<IDWriteFontFallbackBuilder> fb;
    CHECK(g.dw->CreateFontFallbackBuilder(&fb));
    if (!self) {
        // body text in Segoe UI; emoji code points fall back to `family`
        DWRITE_UNICODE_RANGE ranges[] = {{0x2600, 0x27BF}, {0x1F000, 0x1FAFF}, {0xFE0F, 0xFE0F},
                                         {0x200D, 0x200D}, {0xE0020, 0xE007F}, {0x2190, 0x21FF},
                                         {0x2300, 0x23FF}, {0x2B00, 0x2BFF}, {0x3030, 0x303D},
                                         {0x3297, 0x3299}, {0x00A9, 0x00AE}, {0x2122, 0x2139},
                                         {0x203C, 0x2049}, {0x24C2, 0x24C2}, {0x25AA, 0x25FE},
                                         {0x20E3, 0x20E3}};
        const wchar_t* fam[] = {family.c_str()};
        CHECK(fb->AddMapping(ranges, ARRAYSIZE(ranges), fam, 1, coll, nullptr, nullptr, 1.f));
        ComPtr<IDWriteFontFallback> sys;
        CHECK(g.dw->GetSystemFontFallback(&sys));
        CHECK(fb->AddMappings(sys.Get()));
    }
    ComPtr<IDWriteFontFallback> fallback;
    CHECK(fb->CreateFontFallback(&fallback));

    ComPtr<IDWriteTextFormat> fmt0;
    if (self) {
        CHECK(g.dw->CreateTextFormat(family.c_str(), coll, DWRITE_FONT_WEIGHT_NORMAL,
                                     DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size,
                                     L"pt-br", &fmt0));
    } else {
        CHECK(g.dw->CreateTextFormat(L"Segoe UI", nullptr, DWRITE_FONT_WEIGHT_NORMAL,
                                     DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size,
                                     L"pt-br", &fmt0));
    }
    ComPtr<IDWriteTextFormat1> fmt;
    CHECK(fmt0.As(&fmt));
    CHECK(fmt->SetFontFallback(fallback.Get()));
    CHECK(fmt->SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP));
    return fmt;
}

static void RunCheck(Gfx& g, const std::vector<std::string>& f, bool v1) {
    const std::wstring out = Widen(f[0]);
    auto coll = LoadCollection(g, Widen(f[5]));
    const std::wstring family = Widen(f[6]);
    auto fmt = MakeFormat(g, coll.Get(), family, 64.f, true);
    std::ifstream in(Widen(f[11]), std::ios::binary);
    std::ofstream rep(out, std::ios::binary);
    std::string line;
    int total = 0, fails = 0;
    std::set<std::string> formats;
    const auto mask = v1 ? kAllFormats : kOldFormats;
    const auto level = v1 ? g.paintLevel : DWRITE_PAINT_FEATURE_LEVEL_NONE;
    const bool wantColor = f.size() < 13 || f[12] != "mono";
    while (std::getline(in, line)) {
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (line.empty() || line[0] == '#') continue;
        std::wstring text = FromCodepoints(line);
        ComPtr<IDWriteTextLayout> layout;
        CHECK(g.dw->CreateTextLayout(text.c_str(), UINT32(text.size()), fmt.Get(), 4000.f, 400.f,
                                     &layout));
        Stats st;
        ColorRenderer r(g, nullptr, st, mask, level, false);
        CHECK(layout->Draw(nullptr, &r, 0, 0));
        ++total;
        bool ok = st.notdef == 0 && st.visible == 1 && (!wantColor || (st.colorRuns >= 1 && st.monoVisible == 0));
        if (!wantColor) ok = st.notdef == 0;
        for (auto& s : st.seen) formats.insert(s);
        if (!ok) {
            ++fails;
            rep << "FAIL\t" << line << "\tvisible=" << st.visible << " notdef=" << st.notdef
                << " colorRuns=" << st.colorRuns << " mono=" << st.monoVisible << "\n";
        }
    }
    rep << "# " << total << " sequences, " << fails << " failures\n";
    std::string s;
    for (auto& v : formats) s += (s.empty() ? "" : ",") + v;
    printf("%s\tchecked=%d\tfailures=%d\t%s\n", f[0].c_str(), total, fails, s.c_str());
}

static void RunJob(Gfx& g, const std::vector<std::string>& f) {
    const std::string mode = f[8];
    if (mode == "check1" || mode == "check0") {
        RunCheck(g, f, mode == "check1");
        return;
    }
    const std::wstring out = Widen(f[0]);
    const UINT w = std::stoul(f[1]), h = std::stoul(f[2]);
    const std::string bg = f[3], fgHex = f[4];
    const std::wstring family = Widen(f[6]);
    const float size = std::stof(f[7]);
    const float x = std::stof(f[9]), y = std::stof(f[10]);
    const std::wstring text = Unescape(Widen(f[11]));
    const bool self = f.size() > 12 && f[12] == "self";

    auto coll = LoadCollection(g, Widen(f[5]));
    auto fmt = MakeFormat(g, coll.Get(), family, size, self);
    ComPtr<IDWriteTextLayout> layout;
    CHECK(g.dw->CreateTextLayout(text.c_str(), UINT32(text.size()), fmt.Get(), float(w) - x,
                                 float(h) - y, &layout));

    ComPtr<ID2D1Bitmap1> target;
    D2D1_BITMAP_PROPERTIES1 tp = D2D1::BitmapProperties1(
        D2D1_BITMAP_OPTIONS_TARGET,
        D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED));
    CHECK(g.dc->CreateBitmap(D2D1::SizeU(w, h), nullptr, 0, &tp, &target));
    g.dc->SetTarget(target.Get());
    g.dc->SetDpi(96.f, 96.f);
    g.dc->SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    ComPtr<ID2D1SolidColorBrush> fg;
    CHECK(g.dc->CreateSolidColorBrush(Hex(fgHex), &fg));

    // stats come from a counting pass, so "layout" reports fonts and .notdef too
    Stats st;
    {
        ColorRenderer counter(g, fg.Get(), st, kAllFormats, g.paintLevel, false);
        CHECK(layout->Draw(nullptr, &counter, x, y));
    }
    g.dc->BeginDraw();
    g.dc->Clear(bg == "none" ? D2D1::ColorF(0, 0, 0, 0) : Hex(bg));
    if (mode == "layout") {
        g.dc->DrawTextLayout(D2D1::Point2F(x, y), layout.Get(), fg.Get(),
                             D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
    } else {
        Stats drawn;
        const bool v1 = mode == "v1";
        ColorRenderer r(g, fg.Get(), drawn, v1 ? kAllFormats : kOldFormats,
                        v1 ? g.paintLevel : DWRITE_PAINT_FEATURE_LEVEL_NONE, true);
        CHECK(layout->Draw(nullptr, &r, x, y));
        st.seen = drawn.seen;
    }
    CHECK(g.dc->EndDraw());
    g.dc->SetTarget(nullptr);
    SavePng(g, target.Get(), w, h, out);

    std::string s;
    for (auto& v : st.seen) s += (s.empty() ? "" : ",") + v;
    printf("%s\tnotdef=%d\t%s\n", f[0].c_str(), st.notdef, s.c_str());
}

int wmain(int argc, wchar_t** argv) {
    if (argc < 2) {
        fprintf(stderr, "usage: dwtest jobs.tsv\n");
        return 2;
    }
    CoInitializeEx(nullptr, COINIT_MULTITHREADED);
    try {
        Gfx g;
        g.Init();
        printf("#paint_feature_level\t%d\n", int(g.paintLevel));
        std::ifstream in(argv[1], std::ios::binary);
        std::string line;
        int n = 0;
        while (std::getline(in, line)) {
            if (!line.empty() && line.back() == '\r') line.pop_back();
            if (line.empty() || line[0] == '#') continue;
            auto f = Split(line);
            if (f.size() < 12) {
                fprintf(stderr, "bad job line: %s\n", line.c_str());
                return 2;
            }
            RunJob(g, f);
            ++n;
        }
        fprintf(stderr, "%d jobs done\n", n);
    } catch (HRESULT) {
        return 1;
    }
    return 0;
}
