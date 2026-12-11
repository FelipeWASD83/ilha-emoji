# ilha-emoji · amostra de estilo

Teste antes do projeto: 5 emojis (😂 ❤️ 👍 👍🏽 🔥 🐶) em duas variações de kit, para aprovar o estilo. Sem git por enquanto (vem com o projeto, se ele sair).

## O que olhar

- `sheets/comparison.png`: A e B (desenhadas do SVG) ao lado da Segoe UI Emoji atual, em 160 px, 64 px e tamanho de texto (20 px), fundo claro e escuro.
- `sheets/directwrite.png`: as fontes COLRv1 A e B desenhadas pelo DirectWrite, carregadas do arquivo, sem instalar no Windows.
- `sheets/fidelity.txt`: diferença de cor entre o DirectWrite e o SVG original, emoji por emoji.

## As duas variações

- **A · Lustro**: luz de cima à esquerda, gradiente radial com borda escurecida, luz rebatida embaixo, brilho forte com degradê e sombra macia de contato.
- **B · Seda**: gradiente linear curto de cima para baixo, brilho em forma chapada e translúcida, contorno tonal fino (ajuda no tamanho de texto) e sombra chapada deslocada.

As duas usam a mesma paleta e o mesmo desenho; muda só o kit. O kit fica em `tools/kit.py` e cada emoji em `tools/emojis.py` só pede material (pele, coração, fogo...) e efeito (brilho, sombra, blush), então os outros ~3.800 reaproveitam tudo.

## Como refazer

Precisa de um Python com `requirements.txt` instalado (num venv, nada no sistema) e das Build Tools do Visual Studio para o programa de teste.

```powershell
python -m venv .venv
.venv\Scripts\python -m pip install -r requirements.txt
.venv\Scripts\python tools\emojis.py
.venv\Scripts\python tools\build_fonts.py
cmd /c dwrite-test\build.bat
.venv\Scripts\python tools\make_sheets.py
```

`tools\raster.py` sozinho gera uma prévia rápida em `build\preview.png`.

## Pastas

- `svg/A`, `svg/B`: os SVGs gerados (nomes no padrão do Noto, `emoji_u1f602.svg`).
- `fonts/`: `ilha-emoji-a.ttf` e `ilha-emoji-b.ttf`, COLRv1 feitas pelo nanoemoji.
- `dwrite-test/`: o programa de teste em C++ (DirectWrite + Direct2D, rasterizador WARP).
- `build/`: rascunho (pode apagar).
