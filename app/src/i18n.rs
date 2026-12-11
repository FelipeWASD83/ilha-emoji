//! The texts, in Portuguese and English. The language follows Windows unless settings.json or --lang says otherwise.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Pt,
    En,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::Pt => "pt",
            Lang::En => "en",
        }
    }

    pub fn parse(s: &str) -> Option<Lang> {
        match s.to_ascii_lowercase().as_str() {
            "pt" | "pt-br" | "pt_br" => Some(Lang::Pt),
            "en" | "en-us" | "en_us" => Some(Lang::En),
            _ => None,
        }
    }

    pub fn system() -> Lang {
        // primary language 0x16 is Portuguese
        let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
        if id & 0x3ff == 0x16 { Lang::Pt } else { Lang::En }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum K {
    AppName,
    Headline,
    Sub,
    Now,
    After,
    NowFont,
    AfterTwemoji,
    AfterImported,
    Apply,
    ApplyAgain,
    Revert,
    Import,
    UseTwemoji,
    Working,
    WorkingUac,
    StOriginal,
    StOriginalD,
    StApplied,
    StAppliedD,
    StPending,
    StPendingD,
    StRevPending,
    StRevPendingD,
    StUndone,
    StUndoneD,
    StBroken,
    StBrokenD,
    NoteLogon,
    NoteApps,
    Credit,
    License,
    CheckUpdate,
    Checking,
    UpToDate,
    Download,
    Downloading,
    Downloaded,
    UpdateFailed,
    DoneApplied,
    DoneReverted,
    Cancelled,
    Failed,
    ImportBad,
    Sentence,
    TestMode,
}

pub fn t(l: Lang, k: K) -> &'static str {
    use K::*;
    let (pt, en) = match k {
        AppName => ("Emojis da Ilha", "Island Emoji"),
        Headline => ("Os emojis do Windows, trocados pelo Twemoji", "Windows emoji, swapped for Twemoji"),
        Sub => (
            "Troca a fonte Segoe UI Emoji do sistema. O arquivo original nunca é mexido, e Voltar ao original desfaz tudo.",
            "Swaps the system font Segoe UI Emoji. The original file is never touched, and Back to original undoes everything.",
        ),
        Now => ("Agora", "Now"),
        After => ("Depois de aplicar", "After applying"),
        NowFont => ("Segoe UI Emoji do Windows", "Windows Segoe UI Emoji"),
        AfterTwemoji => ("Twemoji 17.0.3", "Twemoji 17.0.3"),
        AfterImported => ("Fonte importada", "Imported font"),
        Apply => ("Aplicar", "Apply"),
        ApplyAgain => ("Aplicar de novo", "Apply again"),
        Revert => ("Voltar ao original", "Back to original"),
        Import => ("Importar fonte…", "Import font…"),
        UseTwemoji => ("Usar o Twemoji", "Use Twemoji"),
        Working => ("Trabalhando…", "Working…"),
        WorkingUac => ("Confirme no aviso do Windows…", "Confirm in the Windows prompt…"),
        StOriginal => ("Original do Windows", "Windows original"),
        StOriginalD => ("Os emojis são os da Segoe UI Emoji, como vieram no Windows.", "Emoji come from Segoe UI Emoji, as Windows shipped it."),
        StApplied => ("Aplicado", "Applied"),
        StAppliedD => ("Os apps do Windows desenham os emojis com a fonte nova.", "Windows apps draw emoji with the new font."),
        StPending => ("Aplicado, falta sair e entrar", "Applied, sign out and back in"),
        StPendingD => (
            "Saia da conta do Windows e entre de novo para os apps pegarem a fonte nova.",
            "Sign out of Windows and back in so apps pick up the new font.",
        ),
        StRevPending => ("Original de volta, falta sair e entrar", "Original is back, sign out and back in"),
        StRevPendingD => (
            "Saia da conta do Windows e entre de novo para os apps voltarem à Segoe UI Emoji.",
            "Sign out of Windows and back in so apps go back to Segoe UI Emoji.",
        ),
        StUndone => ("Desfeito por uma atualização do Windows", "Undone by a Windows update"),
        StUndoneD => (
            "O Windows pôs a fonte original de volta. Aplique de novo se quiser.",
            "Windows put the original font back. Apply again if you want it.",
        ),
        StBroken => ("A fonte sumiu", "The font is gone"),
        StBrokenD => (
            "O registro aponta para a fonte do app, mas o arquivo não está mais lá. Aplique de novo ou volte ao original.",
            "The registry points at the app's font, but the file is gone. Apply again or go back to the original.",
        ),
        NoteLogon => (
            "Aplicar e Voltar pedem permissão de administrador. Depois, saia e entre de novo no Windows.",
            "Apply and Back to original ask for admin permission. Then sign out and back in.",
        ),
        NoteApps => (
            "Firefox e Discord trazem emojis próprios e não mudam.",
            "Firefox and Discord ship their own emoji and do not change.",
        ),
        Credit => ("Emojis: Twemoji, por Twitter e colaboradores", "Emoji: Twemoji, by Twitter and contributors"),
        License => ("licença CC-BY 4.0", "CC-BY 4.0 license"),
        CheckUpdate => ("Procurar atualização", "Check for updates"),
        Checking => ("Procurando…", "Checking…"),
        UpToDate => ("Está na versão mais nova", "Up to date"),
        Download => ("Baixar a versão", "Download version"),
        Downloading => ("Baixando…", "Downloading…"),
        Downloaded => (
            "Salvo em Downloads. Descompacte e rode o install.ps1.",
            "Saved to Downloads. Unzip it and run install.ps1.",
        ),
        UpdateFailed => ("Não deu para procurar", "Could not check"),
        DoneApplied => ("Aplicado. Saia e entre de novo no Windows.", "Applied. Sign out and back in."),
        DoneReverted => ("Original de volta. Saia e entre de novo no Windows.", "Original is back. Sign out and back in."),
        Cancelled => ("Cancelado no aviso do Windows.", "Cancelled in the Windows prompt."),
        Failed => ("Não deu certo:", "It did not work:"),
        ImportBad => ("Essa fonte não serve:", "This font does not work:"),
        Sentence => ("Bom dia! ☀️ Bora? 😂🔥👍🏽 Saudade 🥹❤️ 🇧🇷", "Good morning! ☀️ Ready? 😂🔥👍🏽 Miss you 🥹❤️ 🇧🇷"),
        TestMode => ("modo de teste", "test mode"),
    };
    match l {
        Lang::Pt => pt,
        Lang::En => en,
    }
}
