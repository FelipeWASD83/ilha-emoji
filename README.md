# Emojis da Ilha (Island Emoji)

Troca os emojis do Windows 11 (a fonte Segoe UI Emoji) pelo **Twemoji**, e volta ao original com um botão.
Faz parte da família da Ilha e do Desktop Glow: janela preta, cantos arredondados, em português e inglês.

## O que ele faz

- Mostra lado a lado os emojis de agora e os de depois de aplicar.
- **Aplicar**: gera, no seu PC, uma fonte com os desenhos do Twemoji e o nome "Segoe UI Emoji", grava em
  `C:\Windows\Fonts\IslandEmoji-<código>.ttf` e aponta o valor `Segoe UI Emoji (TrueType)` do registro
  (`HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts`) para ela. O valor que estava lá é guardado antes, em
  `C:\ProgramData\IlhaEmoji\backup.json`.
- **Voltar ao original**: devolve exatamente o valor guardado (mesmo texto, mesmo tipo) e apaga a fonte gerada.
- **O `seguiemj.ttf` do Windows nunca é mexido.** O que o Twemoji não tem desenho (símbolos monocromáticos, emoji
  mais novo que o Twemoji) vem copiado da Segoe UI Emoji do seu PC: nunca aparece quadrado vazio.
- **Importar fonte…**: no lugar do Twemoji, usa uma fonte de emoji que você já tenha (`.ttf` ou `.ttc`), com a mesma
  troca e o mesmo Voltar. A fonte importada fica guardada em `C:\ProgramData\IlhaEmoji\imported` enquanto estiver
  aplicada.
- **Procurar atualização**: confere as releases do GitHub, baixa o pacote novo para Downloads, confere o SHA-256 e
  mostra o arquivo no Explorador. Ele nunca abre nem descompacta nada sozinho.

Sem driver, sem serviço, sem nada no kernel: é só um arquivo de fonte e um valor do registro.

## Como usar

1. Abra **Emojis da Ilha** no Menu Iniciar. Abrir não pede administrador.
2. Clique em **Aplicar**. O Windows pede permissão (só para Aplicar e Voltar).
3. **Saia e entre de novo no Windows** (ou reinicie). Os apps que já estavam abertos guardam a fonte antiga até lá.
4. Para desfazer: **Voltar ao original**, e sair e entrar de novo.

O que não muda: **Firefox e Discord** desenham os emojis com uma fonte própria. As bandeiras de Escócia, Inglaterra
e País de Gales aparecem como a bandeira preta no texto do Windows, igual acontece com a Segoe UI Emoji original
(limite do DirectWrite).

Se uma atualização grande do Windows desfizer a troca, o app mostra "Desfeito pelo Windows" e é só aplicar de novo.

## Instalar e desinstalar

Do pacote da release (descompactado):

```powershell
powershell -ExecutionPolicy Bypass -File install.ps1
```

Da pasta do código: `powershell -ExecutionPolicy Bypass -File ferramentas\install.ps1`.

Instala em `%LOCALAPPDATA%\Programs\IlhaEmoji` com atalho no Menu Iniciar, sem administrador. Para desinstalar, o
mesmo comando com `-Remove`: se os emojis estiverem trocados, ele volta ao original antes (pede permissão uma vez;
cancelando, nada é removido).

## Linha de comando

Para o Desktop Glow e para scripts, sem janela:

```powershell
IlhaEmoji.exe status [--json]
IlhaEmoji.exe apply [--source fonte.ttf]
IlhaEmoji.exe revert
```

Saída: 0 feito, 1 falhou, 2 uso errado, 3 cancelado na janela de permissão. O exe é um programa de janela; no
PowerShell, espere por ele com um pipe (`IlhaEmoji.exe status | Out-String`) ou `Start-Process -Wait`.

## Créditos e licença

**Emojis: Twemoji, por Twitter e colaboradores**, do fork mantido em
[github.com/jdecked/twemoji](https://github.com/jdecked/twemoji) (versão 17.0.3). Os desenhos são licenciados sob
[CC-BY 4.0](https://creativecommons.org/licenses/by/4.0/) (texto em `LICENSE-GRAPHICS.txt`); o código do Twemoji é
MIT. Para virar fonte, os desenhos foram convertidos para COLRv1 (com camadas COLRv0 para apps antigos), sem mudar
o desenho.

O código deste app é MIT (`LICENSE`).

## Para quem mexe no código

Rust (crate `windows`, Direct2D e DirectWrite, sem WebView) em `app/`; a fonte é gerada por Python em `font/`.
Detalhes, modo de teste e armadilhas no `CLAUDE.md`. A pesquisa que escolheu o jeito de trocar está em
`docs/pesquisa-troca-da-fonte-de-emoji.md`.
