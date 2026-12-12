# CLAUDE.md: ilha-emoji

Emojis da Ilha (Island Emoji): app em Rust que troca a fonte de emoji do Windows 11 (Segoe UI Emoji) pelo Twemoji e
volta ao original. Família da Ilha e do Desktop Glow. Código em inglês; conversa, CHANGELOG e commits em português.

## Regras deste projeto

- **Nunca aplicar no Windows de verdade sem o OK do dono do PC** (é registro do sistema). Teste é sempre no modo
  de teste (abaixo). O caminho real do UAC só roda com esse OK.
- **Só fonte e registro, sempre reversível.** Sem driver, serviço, tarefa agendada ou nada de kernel. O
  `seguiemj.ttf` nunca é tocado; o pacote leva a fonte com nome próprio ("Island Emoji") e a cópia com o nome
  "Segoe UI Emoji" só é gerada no PC da pessoa, na hora de aplicar.
- **Crédito obrigatório**: "Twemoji, por Twitter e colaboradores", com a licença CC-BY 4.0, no app (rodapé), no README
  e no site do Desktop Glow quando entrar lá. Nada da Apple, WhatsApp ou outro conjunto proprietário.
- **Teto de CPU**: build e teste pesado por `python tools/run_capped.py --cpu 20 -- <comando>` e `cargo -j 2`: o build não
  pode tomar o processador inteiro.
- `amostra/` é histórico (o teste de estilo de antes do projeto): não apagar.
- Desktop Glow: o app entra lá desde a 1.7.0 dele (11/12/2026): zip de release pelo `ferramentas\publicar-versao.ps1
  -SoGerar`, escolher na tela, `apply` no fim se a opção estiver ligada e `revert` antes de desinstalar. Mudar a CLI
  (`status --json`, `apply`, `revert`, códigos de saída, `--quit`), a pasta de instalação ou o nome do atalho quebra
  o instalador de lá.

## Como funciona

- `app/assets/IslandEmoji-Twemoji.ttf` (gerada por `font/build_font.py` dos SVGs do jdecked/twemoji 17.0.3, por
  nanoemoji/picosvg) tem COLRv1 e camadas COLRv0. Vai embutida no exe.
- Aplicar (`app/src/system.rs`): guarda o valor original de `Segoe UI Emoji (TrueType)` em
  `%ProgramData%\IlhaEmoji\backup.json` (só se ainda não houver backup), junta a fonte com a Segoe do PC
  (`merge.rs`: o que falta vem da Segoe), grava `%WINDIR%\Fonts\IslandEmoji-<sha8>.ttf`, aponta o registro, manda
  WM_FONTCHANGE. Voltar restaura o valor e o tipo exatos e apaga os nossos arquivos (arquivo travado sai no reboot,
  MoveFileEx).
- Estados: original, aplicado, aplicado esperando logon, voltado esperando logon, desfeito pelo Windows, quebrado.
- Elevação: o próprio exe com `--elevated apply|revert --result <json>` por ShellExecuteEx "runas". Só Aplicar e
  Voltar pedem UAC; abrir não.
- Interface: Win32 sem moldura, D3D11 WARP + Direct2D + DirectWrite (sem WebView). Redesenha só quando muda.
- **Memória**: desenhar a Segoe UI Emoji (COLRv1 com gradientes) pelo Direct2D deixa ~1 MB por glifo preso no
  processo, e nada devolve (ClearResources, contexto novo, fábrica nova: medido). Por isso o cartão "Agora" é
  desenhado por uma cópia do exe que sai logo (`--atlas <arquivo>`, `atlas.rs`), e a janela mostra as imagens,
  reduzidas na CPU para o tamanho da tela e desenhadas 1:1 (os filtros bons do Direct2D custam 20 a 30 MB de shader
  no WARP). Resultado: ~100 MB privados (era ~131). O `tests/gui_test.py` cobra menos de 110 MB.

## Modo de teste

- `ILHA_EMOJI_TEST_ROOT=<pasta>`: registro em `HKCU\Software\IlhaEmojiTest\Fonts`, fontes em `<pasta>\Fonts`,
  dados em `<pasta>\data`, settings em `<pasta>\settings.json`. Sem elevação e sem WM_FONTCHANGE.
- `ILHA_EMOJI_HIDDEN=1` (só com o TEST_ROOT): janela fora da tela, sem roubar foco.
- `ILHA_EMOJI_UPDATE_FEED` e `ILHA_EMOJI_DOWNLOAD_DIR`: atualizador contra um feed e uma pasta de teste.
- `IlhaEmoji.exe --screenshot <pasta> [--lang pt|en] [--size 3440x1440] [--import f] [--name f]`: print fora da tela.

## Testes

```powershell
python tools/run_capped.py --cpu 20 -- cargo test --release --manifest-path app/Cargo.toml -j 2
.venv\Scripts\python tests\apply_test.py     # ponta a ponta no modo de teste (29 checagens)
.venv\Scripts\python tests\gui_test.py       # janela escondida, memória, clique em Aplicar, --quit
.venv\Scripts\python tests\check_font.py     # HarfBuzz: cada sequência vira um glifo colorido
.venv\Scripts\python tests\dwrite_proof.py   # DirectWrite: sem .notdef, fallback da Segoe em cor
.venv\Scripts\python tools\make_sheets.py    # sheets/todos-os-emojis.png e sheets/comparacao.png
```

`tests/dwrite_proof.py` e `tools/make_sheets.py` precisam do `build/dwtest/dwtest.exe` (`tools\dwtest\build.bat`).

## Pacote e release

- `ferramentas\build.ps1`: exe e `dist\IlhaEmoji-<v>-win-x64.zip` (+ `.sha256`), com IlhaEmoji.exe, install.ps1,
  README, LICENSE, LICENSE-GRAPHICS.txt e CHANGELOG no topo do zip (o atualizador exige exe e install.ps1 ali).
- `ferramentas\publicar-versao.ps1`: release no GitHub (feita à mão, nunca por agente). `-SoGerar <pasta>`: só o zip, do último commit.
- `ferramentas\install.ps1`: `%LOCALAPPDATA%\Programs\IlhaEmoji`, atalho no Menu Iniciar ("Emojis da Ilha" em
  Windows pt, "Island Emoji" nos outros). `-Remove` volta ao original antes (UAC; cancelou, não remove nada).
  `-Root` e `-ShortcutDir` para teste.
- Versão em `app/Cargo.toml` (o build.rs grava no exe) e no topo do CHANGELOG.
- O ícone (`icone/icone.ico`, embutido no exe pelo `build.rs`) é o desenho `island_emoji` da família do Desktop Glow.

## Armadilhas

- Bandeiras com tag (Escócia, Inglaterra, País de Gales) viram 🏴 no DirectWrite com texto Segoe UI, igual à Segoe
  original. Não é bug da fonte.
- Firefox e Discord têm fonte de emoji própria e não mudam.
- O exe é de janela: a CLI escreve no console de quem chamou, mas o PowerShell só espera com pipe ou
  `Start-Process -Wait`.
- O processo elevado não herda o `ILHA_EMOJI_TEST_ROOT`: no modo de teste nada é elevado.
- Atualização grande do Windows pode reescrever o valor do registro: o app mostra "Desfeito pelo Windows".
