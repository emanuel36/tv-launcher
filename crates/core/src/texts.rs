//! Every text that the user sees, in the three languages of the launcher. The fixed ones of the
//! settings and of the other screens are in `labels`.

use serde::{Deserialize, Serialize};

use crate::labels::Label;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    English,
    Portuguese,
    Spanish,
}

impl Language {
    /// Takes a name such as `pt-BR`. Languages that the launcher does not have become English.
    pub fn from_locale(locale: &str) -> Self {
        match locale
            .split(['-', '_'])
            .next()
            .unwrap_or_default()
            .to_lowercase()
            .as_str()
        {
            "pt" => Self::Portuguese,
            "es" => Self::Spanish,
            _ => Self::English,
        }
    }

    pub(crate) fn pick<T>(self, english: T, portuguese: T, spanish: T) -> T {
        match self {
            Self::English => english,
            Self::Portuguese => portuguese,
            Self::Spanish => spanish,
        }
    }
}

/// A text to show. Those about a game have its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Text {
    WhatToDo,
    Sleep,
    ShutDown,
    SleepQuestion,
    ShutDownQuestion,
    OpenMayLoseProgress(String),
    NotInstalled,
    NotRemoved,
    ExitLauncher,
    Cancel,
    StillOpening(String),
    WaitForIt,
    SeeItOpening,
    StillOpen(String),
    CloseBefore(String),
    ResumeGame(String),
    DidNotOpen(String),
    SteamMayAsk,
    OpenBigPicture,
    TryAgain,
    Back,
    NoGames,
    Play,
    Resume,
    PowerOrExit,
    Running,
    Opening,
    IsOpen(String),
    CloseGame,
    SeeOtherGames,
    CloseQuestion(String),
    MayLoseProgress,
    ClosingGame,
    NotResponding(String),
    ForcingDoesNotSave,
    MayBeAsking,
    KeepWaiting,
    ForceClose,
    SeeTheGame,
    CannotClose(String),
    CloseAndOpen,
    /// Only a name.
    Name(String),
    HideGame,
    HowToShowAgain,
    ChooseFromPc,
    ChooseGames,
    OpenSettings,
    KeepPicture,
    /// With the seconds that are left.
    GoesBackIn(u32),
    Undo,
    Keep,
}

pub fn text(language: Language, text: &Text) -> String {
    let (english, portuguese, spanish) = match text {
        Text::WhatToDo => (
            "What do you want to do?",
            "O que você quer fazer?",
            "¿Qué quieres hacer?",
        ),
        Text::Sleep => ("Put the PC to sleep", "Suspender o PC", "Suspender el PC"),
        Text::ShutDown => ("Shut down the PC", "Desligar o PC", "Apagar el PC"),
        Text::SleepQuestion => (
            "Put the PC to sleep?",
            "Suspender o PC?",
            "¿Suspender el PC?",
        ),
        Text::ShutDownQuestion => ("Shut down the PC?", "Desligar o PC?", "¿Apagar el PC?"),
        Text::OpenMayLoseProgress(_) => (
            "{} is open. Unsaved progress may be lost.",
            "{} está aberto. O progresso não salvo pode se perder.",
            "{} está abierto. Se puede perder el progreso no guardado.",
        ),
        Text::NotInstalled => (
            "The launcher was not installed. Keep its two programs in the same folder and try \
             again.",
            "O launcher não foi instalado. Deixe os dois programas dele na mesma pasta e tente \
             de novo.",
            "El launcher no se instaló. Deja sus dos programas en la misma carpeta y vuelve a \
             intentarlo.",
        ),
        Text::NotRemoved => (
            "The launcher was not completely removed. Try again.",
            "O launcher não foi removido por completo. Tente de novo.",
            "El launcher no se eliminó por completo. Vuelve a intentarlo.",
        ),
        Text::ExitLauncher => (
            "Exit the launcher",
            "Sair do launcher",
            "Salir del launcher",
        ),
        Text::Cancel => ("Cancel", "Cancelar", "Cancelar"),
        Text::StillOpening(_) => (
            "{} is still opening",
            "{} ainda está abrindo",
            "{} todavía se está abriendo",
        ),
        Text::WaitForIt => (
            "Wait for it before opening another game.",
            "Espere ele abrir antes de escolher outro jogo.",
            "Espera a que se abra antes de abrir otro juego.",
        ),
        Text::SeeItOpening => ("See it opening", "Ver abrindo", "Ver cómo se abre"),
        Text::StillOpen(_) => (
            "{} is still open",
            "{} ainda está aberto",
            "{} sigue abierto",
        ),
        Text::CloseBefore(_) => (
            "Close it before opening {}. Unsaved progress may be lost.",
            "Feche-o antes de abrir {}. O progresso não salvo pode se perder.",
            "Ciérralo antes de abrir {}. Se puede perder el progreso no guardado.",
        ),
        Text::ResumeGame(_) => ("Resume {}", "Continuar {}", "Continuar {}"),
        Text::DidNotOpen(_) => ("{} didn't open", "{} não abriu", "{} no se abrió"),
        Text::SteamMayAsk => (
            "Steam may be asking for a sign-in, an update or a cloud save choice.",
            "A Steam pode estar pedindo login, atualização ou uma escolha de salvamento na nuvem.",
            "Puede que Steam pida iniciar sesión, actualizar o elegir una partida de la nube.",
        ),
        Text::OpenBigPicture => (
            "Open Big Picture",
            "Abrir o Big Picture",
            "Abrir Big Picture",
        ),
        Text::TryAgain => ("Try again", "Tentar de novo", "Reintentar"),
        Text::Back => ("Back", "Voltar", "Volver"),
        Text::NoGames => (
            "No games in the launcher",
            "Nenhum jogo no launcher",
            "No hay juegos en el launcher",
        ),
        Text::Play => ("Play", "Jogar", "Jugar"),
        Text::Resume => ("Resume", "Continuar", "Continuar"),
        Text::PowerOrExit => ("Power or exit", "Desligar ou sair", "Apagar o salir"),
        Text::Running => ("Running", "Em andamento", "En curso"),
        Text::Opening => ("Opening…", "Abrindo…", "Abriendo…"),
        Text::IsOpen(_) => ("{} is open", "{} está aberto", "{} está abierto"),
        Text::CloseGame => ("Close game", "Fechar o jogo", "Cerrar el juego"),
        Text::SeeOtherGames => ("See other games", "Ver outros jogos", "Ver otros juegos"),
        Text::CloseQuestion(_) => ("Close {}?", "Fechar {}?", "¿Cerrar {}?"),
        Text::MayLoseProgress => (
            "Unsaved progress may be lost.",
            "O progresso não salvo pode se perder.",
            "Se puede perder el progreso no guardado.",
        ),
        Text::ClosingGame => ("Closing the game", "Fechando o jogo", "Cerrando el juego"),
        Text::NotResponding(_) => ("{} isn't responding", "{} não respondeu", "{} no responde"),
        Text::ForcingDoesNotSave => (
            "Forcing it to close ends the game right away, without saving.",
            "Forçar o fechamento encerra o jogo na hora, sem salvar.",
            "Forzar el cierre termina el juego al instante, sin guardar.",
        ),
        Text::MayBeAsking => (
            "It may be asking something on its own screen. Forcing it to close doesn't save.",
            "Ele pode estar perguntando algo na própria tela. Forçar o fechamento não salva.",
            "Puede que pregunte algo en su propia pantalla. Forzar el cierre no guarda.",
        ),
        Text::KeepWaiting => ("Keep waiting", "Esperar mais", "Seguir esperando"),
        Text::ForceClose => ("Force close", "Forçar o fechamento", "Forzar el cierre"),
        Text::SeeTheGame => ("See the game", "Ver o jogo", "Ver el juego"),
        Text::CannotClose(_) => (
            "Windows doesn't allow closing {}",
            "O Windows não deixa fechar {}",
            "Windows no permite cerrar {}",
        ),
        Text::CloseAndOpen => (
            "Close it and open the other",
            "Fechar e abrir o outro",
            "Cerrarlo y abrir el otro",
        ),
        Text::Name(name) => return name.clone(),
        Text::HideGame => ("Hide this game", "Ocultar este jogo", "Ocultar este juego"),
        Text::HowToShowAgain => (
            "To show it again, go to Settings, Games, Choose games.",
            "Para mostrar de novo, use Configurações, Jogos, Escolher jogos.",
            "Para volver a mostrarlo, ve a Ajustes, Juegos, Elegir juegos.",
        ),
        Text::ChooseFromPc => (
            "Choose from your Steam games and the programs installed on this PC.",
            "Escolha entre os jogos da Steam e os programas instalados neste PC.",
            "Elige entre tus juegos de Steam y los programas instalados en este PC.",
        ),
        Text::ChooseGames => ("Choose games", "Escolher jogos", "Elegir juegos"),
        Text::OpenSettings => ("Open settings", "Abrir configurações", "Abrir ajustes"),
        Text::KeepPicture => (
            "Is the picture good?",
            "A imagem ficou boa?",
            "¿Se ve bien la imagen?",
        ),
        Text::GoesBackIn(_) => (
            "Without an answer, it goes back in {} s.",
            "Sem resposta, ela volta como estava em {} s.",
            "Sin respuesta, vuelve a como estaba en {} s.",
        ),
        Text::Undo => ("Go back", "Voltar como estava", "Volver a como estaba"),
        Text::Keep => ("Keep it", "Manter assim", "Dejarla así"),
    };
    let written = language.pick(english, portuguese, spanish);
    match text {
        Text::StillOpening(name)
        | Text::StillOpen(name)
        | Text::CloseBefore(name)
        | Text::ResumeGame(name)
        | Text::DidNotOpen(name)
        | Text::IsOpen(name)
        | Text::CloseQuestion(name)
        | Text::NotResponding(name)
        | Text::CannotClose(name)
        | Text::OpenMayLoseProgress(name) => written.replace("{}", name),
        Text::GoesBackIn(seconds) => written.replace("{}", &seconds.to_string()),
        _ => written.to_owned(),
    }
}

/// How many games the launcher shows.
pub fn shown(language: Language, count: usize) -> String {
    let words = match count {
        1 => (
            "game in the launcher",
            "jogo no launcher",
            "juego en el launcher",
        ),
        _ => (
            "games in the launcher",
            "jogos no launcher",
            "juegos en el launcher",
        ),
    };
    format!("{count} {}", language.pick(words.0, words.1, words.2))
}

/// What a search brought.
pub fn new_found(language: Language, count: usize) -> String {
    let words = match count {
        0 => return Label::NothingNew.text(language).to_owned(),
        1 => (
            "new game found",
            "jogo novo encontrado",
            "juego nuevo encontrado",
        ),
        _ => (
            "new games found",
            "jogos novos encontrados",
            "juegos nuevos encontrados",
        ),
    };
    format!("{count} {}", language.pick(words.0, words.1, words.2))
}

/// The line under the name of a game, such as "22 h played · yesterday". `days` is how many days
/// ago it was last played.
pub fn played(language: Language, minutes: Option<u32>, days: Option<i64>) -> String {
    let hours = minutes
        .map(|minutes| minutes / 60)
        .filter(|hours| *hours > 0)
        .map(|hours| {
            let word = language.pick(
                "played",
                if hours == 1 { "jogada" } else { "jogadas" },
                if hours == 1 { "jugada" } else { "jugadas" },
            );
            format!("{hours} h {word}")
        });
    let when = days.map(|days| ago(language, days));
    match (hours, when) {
        (Some(hours), Some(when)) => format!("{hours} · {when}"),
        (Some(only), None) | (None, Some(only)) => only,
        (None, None) => language
            .pick("never opened", "nunca aberto", "nunca abierto")
            .to_owned(),
    }
}

fn ago(language: Language, days: i64) -> String {
    // The words for one and for several, in each language.
    let (count, [english, portuguese, spanish]) = match days {
        ..=0 => return language.pick("today", "hoje", "hoy").to_owned(),
        1 => return language.pick("yesterday", "ontem", "ayer").to_owned(),
        2..7 => (days, [("day", "days"), ("dia", "dias"), ("día", "días")]),
        7..30 => (
            days / 7,
            [
                ("week", "weeks"),
                ("semana", "semanas"),
                ("semana", "semanas"),
            ],
        ),
        30..365 => (
            days / 30,
            [("month", "months"), ("mês", "meses"), ("mes", "meses")],
        ),
        _ => (
            days / 365,
            [("year", "years"), ("ano", "anos"), ("año", "años")],
        ),
    };
    let (one, several) = language.pick(english, portuguese, spanish);
    let word = if count == 1 { one } else { several };
    match language {
        Language::English => format!("{count} {word} ago"),
        Language::Portuguese => format!("há {count} {word}"),
        Language::Spanish => format!("hace {count} {word}"),
    }
}
#[cfg(test)]
mod tests {
    use super::Language::*;
    use super::*;

    #[test]
    fn follows_the_language_of_windows() {
        let locales = [
            ("pt-PT", Portuguese),
            ("pt", Portuguese),
            ("es-419", Spanish),
        ];
        for (locale, language) in locales
            .into_iter()
            .chain([("de-DE", English), ("", English)])
        {
            assert_eq!(Language::from_locale(locale), language);
        }
    }

    #[test]
    fn every_text_exists_in_every_language() {
        let name = || String::from("Doom");
        let with_name = [
            Text::StillOpening(name()),
            Text::StillOpen(name()),
            Text::CloseBefore(name()),
            Text::ResumeGame(name()),
            Text::DidNotOpen(name()),
            Text::IsOpen(name()),
            Text::CloseQuestion(name()),
            Text::NotResponding(name()),
            Text::CannotClose(name()),
            Text::OpenMayLoseProgress(name()),
        ];
        let others = [
            Text::WhatToDo,
            Text::Sleep,
            Text::ShutDown,
            Text::SleepQuestion,
            Text::ShutDownQuestion,
            Text::NotInstalled,
            Text::NotRemoved,
            Text::ExitLauncher,
            Text::Cancel,
            Text::WaitForIt,
            Text::SeeItOpening,
            Text::SteamMayAsk,
            Text::OpenBigPicture,
            Text::TryAgain,
            Text::Back,
            Text::NoGames,
            Text::Play,
            Text::Resume,
            Text::PowerOrExit,
            Text::Running,
            Text::Opening,
            Text::CloseGame,
            Text::SeeOtherGames,
            Text::MayLoseProgress,
            Text::ClosingGame,
            Text::ForcingDoesNotSave,
            Text::MayBeAsking,
            Text::KeepWaiting,
            Text::ForceClose,
            Text::SeeTheGame,
            Text::CloseAndOpen,
        ];
        for language in [English, Portuguese, Spanish] {
            for written in &with_name {
                assert!(text(language, written).contains("Doom"));
            }
            assert!(others.iter().all(|other| !text(language, other).is_empty()));
        }
        assert_eq!(text(Spanish, &Text::DidNotOpen(name())), "Doom no se abrió");
    }

    #[test]
    fn says_how_much_was_played() {
        for (language, expected) in [
            (English, "22 h played · yesterday"),
            (Portuguese, "22 h jogadas · ontem"),
            (Spanish, "22 h jugadas · ayer"),
        ] {
            assert_eq!(played(language, Some(22 * 60 + 59), Some(1)), expected);
        }
        assert_eq!(played(Portuguese, Some(40), Some(0)), "hoje");
        assert_eq!(played(Portuguese, Some(60), Some(-1)), "1 h jogada · hoje");
        assert_eq!(played(Spanish, Some(60), Some(0)), "1 h jugada · hoy");
        assert_eq!(played(Portuguese, None, None), "nunca aberto");
        assert_eq!(played(English, Some(600), None), "10 h played");
    }

    #[test]
    fn says_how_long_ago() {
        let ago = [
            (2, "2 days ago", "há 2 dias", "hace 2 días"),
            (6, "6 days ago", "há 6 dias", "hace 6 días"),
            (7, "1 week ago", "há 1 semana", "hace 1 semana"),
            (13, "1 week ago", "há 1 semana", "hace 1 semana"),
            (14, "2 weeks ago", "há 2 semanas", "hace 2 semanas"),
            (29, "4 weeks ago", "há 4 semanas", "hace 4 semanas"),
            (30, "1 month ago", "há 1 mês", "hace 1 mes"),
            (60, "2 months ago", "há 2 meses", "hace 2 meses"),
            (364, "12 months ago", "há 12 meses", "hace 12 meses"),
            (365, "1 year ago", "há 1 ano", "hace 1 año"),
            (730, "2 years ago", "há 2 anos", "hace 2 años"),
        ];
        for (days, english, portuguese, spanish) in ago {
            assert_eq!(played(English, None, Some(days)), english);
            assert_eq!(played(Portuguese, None, Some(days)), portuguese);
            assert_eq!(played(Spanish, None, Some(days)), spanish);
        }
    }
}
