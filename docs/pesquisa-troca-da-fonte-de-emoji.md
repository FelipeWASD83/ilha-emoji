# Pesquisa: como trocar a fonte de emoji do Windows 11
Data: 2026-12-11 · Projeto: ilha-emoji

## Pergunta
Como fazer o Windows 11 desenhar o Twemoji no lugar da Segoe UI Emoji de um jeito
que dê para desfazer sempre, sem driver nem serviço, sem tocar no `seguiemj.ttf` e
sem nunca mostrar quadrado vazio no que o Twemoji não tiver.

## Recomendação
Montar, no PC da pessoa e na hora de aplicar, uma fonte só: o Twemoji (COLRv1 e
COLRv0) mais os glifos da Segoe UI Emoji dela que o Twemoji não tem, com o nome
interno "Segoe UI Emoji". Gravar em `C:\Windows\Fonts\IslandEmoji-<hash>.ttf` e
apontar para esse arquivo o valor `Segoe UI Emoji (TrueType)` de
`HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts`, guardando antes o valor
original. Voltar devolve o valor guardado e apaga o nosso arquivo. Depois de
aplicar ou voltar, a pessoa sai e entra de novo no Windows.

## Candidatos avaliados

**1. Fonte juntada com o nome da Segoe (escolhido).** O Windows procura a família
"Segoe UI Emoji" pelo registro, então trocar o arquivo para onde o valor aponta
troca o emoji em todo app que usa a fonte do sistema (DirectWrite e GDI). A junção
resolve o fallback sem depender de mais nada: o que falta no Twemoji sai da própria
Segoe da pessoa, colorido quando era colorido. O `seguiemj.ttf` não é tocado, então
uma atualização do Windows que troque a Segoe continua funcionando e o Voltar
sempre tem para onde voltar. A cópia com o nome "Segoe UI Emoji" só existe no PC da
pessoa: o pacote leva o Twemoji com nome próprio ("Island Emoji"), porque Segoe é
marca da Microsoft.

**2. Fonte com nome próprio + FontLink\SystemLink.** A ideia era deixar a Segoe no
lugar e cadastrar o Twemoji como fonte de fallback. Não serve: o SystemLink é lido
pelo GDI (Uniscribe), e o que a pesquisa encontrou indica que o DirectWrite, que é
quem desenha o Explorador, o Bloco de Notas novo, o painel Win + . e o Edge, não lê
essa chave. Além disso o fallback só entra quando a fonte principal *não tem* o
caractere, e a Segoe tem todos os emojis, então o Twemoji nunca apareceria. Também
não existe entrada SystemLink para Segoe UI Emoji neste PC.

**3. Substituir o `seguiemj.ttf`.** É o que os tutoriais de "emoji do iOS no
Windows" fazem (tomar posse do arquivo e trocar). Descartado: exige mudar a
permissão de um arquivo protegido pelo TrustedInstaller, a próxima atualização do
Windows desfaz ou quebra, e o Voltar depende de uma cópia guardada por nós. O
registro faz o mesmo efeito sem nada disso.

**4. FontSubstitutes.** Serve para trocar um nome de família por outro no GDI. O
DirectWrite também não respeita, e não resolve o fallback. Descartado.

## O que eu testei

Tudo aqui foi rodado neste PC, sem instalar nada no Windows (a fonte é carregada do
arquivo, numa coleção particular do DirectWrite).

- **Segoe UI Emoji deste PC** (`seguiemj.ttf` versão 1.70): COLR versão 1 com
  camadas v0 e pintura v1 para 3487 glifos coloridos, 2028 code points no cmap,
  uma paleta com 65.429 cores. Não tem as bandeiras de país (🇧🇷 sai como "BR") nem
  as de subdivisão. O valor do registro hoje é `seguiemj.ttf`.
- **Cobertura:** o Twemoji 17.0.3 tem 4009 desenhos e cobre as 3944 sequências
  fully-qualified do Unicode 17. A Segoe deste PC não tem nenhum emoji colorido que
  o Twemoji não tenha. Os 600 code points da Segoe que o Twemoji não tem são todos
  monocromáticos (ASCII, setas, símbolos).
- **Fonte gerada** (`app/assets/IslandEmoji-Twemoji.ttf`, 4,8 MB, contra 12,9 MB da
  Segoe): HarfBuzz montou as 5216 sequências do `emoji-test.txt` e cada uma deu um
  glifo só, com COLRv1 e COLRv0 (`tests/check_font.py`, 0 falhas).
- **Junção com a Segoe** (`app` em Rust, comando `build-font`): 585 glifos copiados
  e 14 preenchidos; `tests/check_merge.py` comparou os 602 contornos com os da
  Segoe ponto a ponto e as larguras: 0 diferenças.
- **DirectWrite, caminho COLRv1** (o dos apps novos): 5216 sequências, todas um
  glifo colorido, nenhum .notdef. **Caminho só COLRv0** (o dos apps antigos, que
  não pedem v1): 5216, 0 falhas. Os 623 símbolos monocromáticos: 0 .notdef.
- **Fallback colorido provado:** tirei 7 emojis do Twemoji (😀 ❤️ 🔥 🫨 🩵 🐦 👍),
  juntei de novo com a Segoe e os 7 voltaram coloridos, com as camadas da Segoe
  (😀 com 6, 🫨 com 16), nos dois caminhos.
- **Folhas:** `sheets/todos-os-emojis.png` (os 4576 itens, 0 quadrados vazios) e
  `sheets/comparacao.png` (Twemoji x Segoe atual em 20, 64 e 160 px, fundo claro e
  escuro).

## Riscos e o que pode dar errado

- **Cache de fontes.** O Windows guarda as fontes do sistema em cache (o serviço
  FontCache e os arquivos em `%WinDir%\ServiceProfiles\LocalService\AppData\Local\FontCache`).
  Não achei fonte confiável dizendo se a troca de arquivo de uma família que já
  está no cache aparece sem sair e entrar. O app manda `WM_FONTCHANGE` e avisa que
  é preciso sair e entrar; só mexo no FontCache se o teste de verdade mostrar que
  precisa.
- **Arquivo travado.** A fonte em uso fica aberta por vários processos, então não
  dá para sobrescrever. Por isso o arquivo muda de nome a cada conteúdo
  (`IslandEmoji-<hash>.ttf`) e o antigo é apagado, ou marcado para apagar no
  próximo reinício.
- **Atualização do Windows.** Uma atualização pode regravar o valor do registro
  para `seguiemj.ttf`. O app percebe ("desfeito pelo Windows") e oferece aplicar de
  novo; o `backup.json` continua guardando o valor original.
- **Bandeiras com tag (Escócia, Inglaterra, País de Gales).** O DirectWrite deixa
  os caracteres de tag na fonte do texto (Segoe UI) e só manda o 🏴 para a fonte de
  emoji, então essas três viram 🏴 em apps DirectWrite com texto em Segoe UI. Com a
  Segoe original acontece igual. Não é coisa que a fonte resolva.
- **Apps que não usam a fonte do sistema.** Firefox e Discord trazem emoji próprio e
  não mudam. Apps que embutem a Segoe também não.
- **Custo de sair:** zero. O `seguiemj.ttf` nunca é tocado; Voltar devolve o valor
  exato do registro.

## Confirmado / inferência / incerto

Confirmado (testado aqui): tudo da seção "O que eu testei"; o valor atual do
registro; que a Segoe não tem entrada SystemLink; que o DirectWrite deste PC tem o
nível de pintura 2 (COLRv1); que a bandeira da Escócia quebra igual com a Segoe.

Inferência: que trocar o valor do registro faz o Windows usar o arquivo novo depois
de sair e entrar (é como toda fonte instalada funciona, e é o que os projetos de
troca de emoji fazem); que valor com caminho completo para fora de `Fonts` também
funcionaria (o "instalar por atalho" grava assim), mas o app não usa isso; que o
Edge desenha certo as bandeiras com tag, porque o Chromium agrupa a sequência
inteira antes de escolher a fonte.

Incerto: se o DirectWrite lê o SystemLink (as fontes dizem que não, nenhuma é da
Microsoft); se precisa limpar o cache de fontes; se sair e entrar basta ou se algum
processo (o painel Win + .) só pega depois de reiniciar. Isso se confere no teste de
verdade, com o OK do dono do PC.

## Fontes

- [Twemoji (fork jdecked)](https://github.com/jdecked/twemoji): v17.0.3, código MIT e
  desenhos CC-BY 4.0.
- [CC-BY 4.0](https://creativecommons.org/licenses/by/4.0/) e
  [boas práticas de atribuição](https://wiki.creativecommons.org/Best_practices_for_attribution):
  como o crédito precisa aparecer.
- [emoji-test.txt do Unicode 17](https://www.unicode.org/Public/17.0.0/emoji/emoji-test.txt):
  a lista de sequências usada nos testes.
- [Segoe UI Emoji na Microsoft Learn](https://learn.microsoft.com/en-us/typography/font-list/segoe-ui-emoji):
  versão e arquivo da fonte.
- [Fonts and layout (Microsoft)](https://learn.microsoft.com/en-us/globalization/fonts-layout/fonts):
  fallback de fontes no Windows.
- [revert-windows-11-emojis](https://github.com/jadenkiu/revert-windows-11-emojis) e
  [Replace Windows 11 emoji font with iOS emojis](https://jtechforums.org/t/replace-windows-11-emoji-font-with-ios-emojis/3965):
  o caminho de substituir o `seguiemj.ttf` (descartado).
- [Country-Flag-Emojis-for-Windows](https://github.com/perguto/Country-Flag-Emojis-for-Windows)
  e [a issue 10](https://github.com/perguto/Country-Flag-Emojis-for-Windows/issues/10),
  [NotoColorEmoji-flagsonly](https://github.com/skyrocketingHong/NotoColorEmoji-flagsonly_WindowsCompatible):
  bandeiras por fonte extra e os limites do fallback.
- [windows-10-font-fallback-reg](https://github.com/Jamesits/windows-10-font-fallback-reg),
  [FontLink-GUI](https://github.com/VaslD/FontLink-GUI),
  [Notepad++: font linking](https://community.notepad-plus-plus.org/topic/23878/font-linking-to-display-glyphs-not-in-font)
  e [o gist do CrendKing](https://gist.github.com/CrendKing/c162f5a16507d2163d58ee0cf542e695):
  o SystemLink e o fato de ele valer para o GDI, não para o DirectWrite.
- [Rebuild font cache in Windows 11 (ElevenForum)](https://www.elevenforum.com/t/rebuild-font-cache-in-windows-11.2059/#post-44837)
  e [emojis como quadrados (ElevenForum)](https://www.elevenforum.com/t/all-of-my-emojis-are-showing-as-small-squares.38950/latest):
  o cache de fontes e o que acontece quando o registro aponta para arquivo errado.
