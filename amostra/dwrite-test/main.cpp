// dwtest: renders text with DirectWrite + Direct2D into PNG files, using
// font files loaded straight from disk (never installed in Windows).
//
// Usage: dwtest.exe <jobs.tsv>
// One job per line, tab separated:
//   out.png  width  height  bg  fg  fontfile  emojiFamily  sizePx  mode  x  y  text
// bg: "none" (transparent) or RRGGBB.  fg: RRGGBB.
// fontfile: "-" for the system collection, else a .ttf path. emojiFamily is the
// family emoji code points fall back to (body text is always Segoe UI).
// mode:
//   layout  ID2D1DeviceContext::DrawTextLayout with ENABLE_COLOR_FONT, the
//           path an ordinary Direct2D app takes.
//   v1      custom text renderer: IDWriteFactory8::TranslateColorGlyphRun at
//           the context's paint feature level, then DrawPaintGlyphRun for
//           COLR paint trees (COLRv1) and the matching call for other formats.
// For every job one line goes to stdout: out path, then the glyph image
// formats DirectWrite handed back (v1 mode) so a COLRv1 hit is provable.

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

static D2D1_COLOR_F Hex(const std::string& h, float a = 1.f) {
    unsigned v = std::stoul(h, nullptr, 16);
    return D2D1::ColorF(((v >> 16) & 255) / 255.f, ((v >> 8) & 255) / 255.f, (v & 255) / 255.f, a);
}

static const char* FormatName(DWRITE_GLYPH_IMAGE_FORMATS f) {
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
        default: return "other";
    }
}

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

// Text renderer that does the color-glyph work itself, so the formats that
// DirectWrite produces are visible and COLRv1 goes through DrawPaintGlyphRun.
class ColorRenderer : public IDWriteTextRenderer {
   public:
    ColorRenderer(Gfx& g, ID2D1Brush* fg, std::set<std::string>& seen)
        : g_(g), fg_(fg), seen_(seen) {}

    // IUnknown (stack object, no real ref counting)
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
        const auto formats = DWRITE_GLYPH_IMAGE_FORMATS_TRUETYPE | DWRITE_GLYPH_IMAGE_FORMATS_CFF |
                             DWRITE_GLYPH_IMAGE_FORMATS_COLR | DWRITE_GLYPH_IMAGE_FORMATS_SVG |
                             DWRITE_GLYPH_IMAGE_FORMATS_PNG | DWRITE_GLYPH_IMAGE_FORMATS_JPEG |
                             DWRITE_GLYPH_IMAGE_FORMATS_TIFF |
                             DWRITE_GLYPH_IMAGE_FORMATS_PREMULTIPLIED_B8G8R8A8 |
                             DWRITE_GLYPH_IMAGE_FORMATS_COLR_PAINT_TREE;
        DWRITE_MATRIX world{};
        GetCurrentTransform(nullptr, &world);
        ComPtr<IDWriteColorGlyphRunEnumerator1> e;
        HRESULT hr = g_.dw->TranslateColorGlyphRun(D2D1::Point2F(x, y), run, desc, formats,
                                                   g_.paintLevel, mm, &world, 0, &e);
        if (hr == DWRITE_E_NOCOLOR) {
            seen_.insert("mono");
            g_.dc->DrawGlyphRun(D2D1::Point2F(x, y), run, fg_, mm);
            return S_OK;
        }
        if (FAILED(hr)) return hr;
        BOOL has = FALSE;
        while (SUCCEEDED(e->MoveNext(&has)) && has) {
            DWRITE_COLOR_GLYPH_RUN1 const* c = nullptr;
            if (FAILED(e->GetCurrentRun(&c))) break;
            const auto o = D2D1::Point2F(c->baselineOriginX, c->baselineOriginY);
            seen_.insert(FormatName(c->glyphImageFormat));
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
    std::set<std::string>& seen_;
};

static ComPtr<IDWriteFontCollection1> LoadCollection(Gfx& g, const std::wstring& file) {
    ComPtr<IDWriteFontCollection1> coll;
    if (file == L"-") {
        CHECK(g.dw->GetSystemFontCollection(FALSE, &coll, FALSE));
        return coll;
    }
    // In-process font set: the file is read by this program only, nothing is
    // registered with Windows.
    ComPtr<IDWriteFontSetBuilder1> b;
    CHECK(g.dw->CreateFontSetBuilder(&b));
    ComPtr<IDWriteFontFile> ff;
    CHECK(g.dw->CreateFontFileReference(file.c_str(), nullptr, &ff));
    CHECK(b->AddFontFile(ff.Get()));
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

static void RunJob(Gfx& g, const std::vector<std::string>& f) {
    const std::wstring out = Widen(f[0]);
    const UINT w = std::stoul(f[1]), h = std::stoul(f[2]);
    const std::string bg = f[3], fgHex = f[4];
    const std::wstring fontFile = Widen(f[5]), family = Widen(f[6]);
    const float size = std::stof(f[7]);
    const std::string mode = f[8];
    const float x = std::stof(f[9]), y = std::stof(f[10]);
    const std::wstring text = Widen(f[11]);

    auto coll = LoadCollection(g, fontFile);

    // Body text in Segoe UI; emoji code points fall back to `family`.
    ComPtr<IDWriteFontFallbackBuilder> fb;
    CHECK(g.dw->CreateFontFallbackBuilder(&fb));
    DWRITE_UNICODE_RANGE ranges[] = {{0x2600, 0x27BF}, {0x1F000, 0x1FAFF}, {0xFE0F, 0xFE0F},
                                     {0x200D, 0x200D}};
    const wchar_t* fam[] = {family.c_str()};
    CHECK(fb->AddMapping(ranges, ARRAYSIZE(ranges), fam, 1, coll.Get(), nullptr, nullptr, 1.f));
    ComPtr<IDWriteFontFallback> sys;
    CHECK(g.dw->GetSystemFontFallback(&sys));
    CHECK(fb->AddMappings(sys.Get()));
    ComPtr<IDWriteFontFallback> fallback;
    CHECK(fb->CreateFontFallback(&fallback));

    ComPtr<IDWriteTextFormat> fmt0;
    CHECK(g.dw->CreateTextFormat(L"Segoe UI", nullptr, DWRITE_FONT_WEIGHT_NORMAL,
                                 DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size,
                                 L"pt-br", &fmt0));
    ComPtr<IDWriteTextFormat1> fmt;
    CHECK(fmt0.As(&fmt));
    CHECK(fmt->SetFontFallback(fallback.Get()));
    CHECK(fmt->SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP));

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

    std::set<std::string> seen;
    g.dc->BeginDraw();
    g.dc->Clear(bg == "none" ? D2D1::ColorF(0, 0, 0, 0) : Hex(bg));
    if (mode == "layout") {
        g.dc->DrawTextLayout(D2D1::Point2F(x, y), layout.Get(), fg.Get(),
                             D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
        seen.insert("(layout)");
    } else {
        ColorRenderer r(g, fg.Get(), seen);
        CHECK(layout->Draw(nullptr, &r, x, y));
    }
    CHECK(g.dc->EndDraw());
    g.dc->SetTarget(nullptr);
    SavePng(g, target.Get(), w, h, out);

    std::string s;
    for (auto& v : seen) s += (s.empty() ? "" : ",") + v;
    printf("%s\t%s\n", f[0].c_str(), s.c_str());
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
