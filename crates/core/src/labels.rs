//! The fixed texts of the settings and of the other screens, in the three languages.

use crate::texts::Language;

/// Writes the enum and its texts together, so that none can be missing.
macro_rules! labels {
    ($($(#[$about:meta])* $name:ident: $english:literal, $portuguese:literal, $spanish:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Label { $($(#[$about])* $name),* }

        impl Label {
            pub const ALL: &[Self] = &[$(Self::$name),*];

            pub fn text(self, language: Language) -> &'static str {
                match self {
                    $(Self::$name => language.pick($english, $portuguese, $spanish),)*
                }
            }
        }
    };
}

labels! {
    Display: "Display", "Tela", "Pantalla";
    Games: "Games", "Jogos", "Juegos";
    Controller: "Controller", "Controle", "Mando";
    Appearance: "Appearance", "Aparência", "Apariencia";
    System: "System", "Sistema", "Sistema";

    KnownDisplays: "Known displays", "Telas conhecidas", "Pantallas conocidas";
    Delay: "Delay before opening", "Espera antes de abrir", "Espera antes de abrir";
    Resolution: "Resolution", "Resolução", "Resolución";
    RefreshRate: "Refresh rate", "Taxa de atualização", "Frecuencia de actualización";
    Hdr: "HDR", "HDR", "HDR";
    Steam: "Steam", "Steam", "Steam";
    ChooseGames: "Choose games", "Escolher jogos", "Elegir juegos";
    SortBy: "Sort by", "Ordem", "Orden";
    ButtonIcons: "Button icons", "Ícones dos botões", "Iconos de los botones";
    BatteryWarning: "Low battery warning", "Avisar bateria baixa", "Avisar de batería baja";
    Language: "Language", "Idioma", "Idioma";
    Animations: "Animations", "Animações", "Animaciones";
    TextSize: "Text size", "Tamanho do texto", "Tamaño del texto";
    Sounds: "Sounds", "Sons", "Sonidos";
    Audio: "Audio when opening", "Áudio ao abrir", "Audio al abrir";
    Startup: "Start with Windows", "Iniciar com o Windows", "Iniciar con Windows";
    Mouse: "Minimize when the mouse moves", "Minimizar ao mexer o mouse",
        "Minimizar al mover el ratón";

    On: "On", "Ligado", "Activado";
    Off: "Off", "Desligado", "Desactivado";
    None: "None", "Nenhuma", "Ninguna";
    FiveSeconds: "5 s", "5 s", "5 s";
    TenSeconds: "10 s", "10 s", "10 s";
    LastPlayed: "Last played", "Último jogado", "Último jugado";
    ByName: "A to Z", "A a Z", "De la A a la Z";
    MostPlayed: "Most played", "Mais jogado", "Más jugado";
    Automatic: "Automatic", "Automático", "Automático";
    /// Of the resolution and of the refresh rate.
    AutomaticMode: "Automatic", "Automática", "Automática";
    Xbox: "Xbox", "Xbox", "Xbox";
    PlayStation: "PlayStation", "PlayStation", "PlayStation";
    At20: "At 20%", "Em 20%", "Al 20 %";
    At10: "At 10%", "Em 10%", "Al 10 %";
    Never: "Never", "Nunca", "Nunca";
    AsWindows: "Same as Windows", "O do Windows", "El de Windows";
    English: "English", "English", "English";
    Portuguese: "Português", "Português", "Português";
    Spanish: "Español", "Español", "Español";
    Full: "Full", "Completas", "Completas";
    Reduced: "Reduced", "Reduzidas", "Reducidas";
    Normal: "Normal", "Normal", "Normal";
    Large: "Large", "Grande", "Grande";
    ToTheTv: "Switch to the TV", "Mudar para a TV", "Cambiar a la TV";
    AsItIs: "Leave as is", "Não mexer", "No cambiar";

    StartsByItself: "Open by itself on this display", "Abrir sozinho nesta tela",
        "Abrirse solo en esta pantalla";
    OpensHere: "Opens by itself", "Abre sozinho", "Se abre solo";
    NoHdr: "Not on this display", "Esta tela não tem", "Esta pantalla no tiene";
    PressToApply: "Press A to apply. If the picture is not good, it goes back by itself in 10 s.",
        "Aperte A para aplicar. Se a imagem não ficar boa, ela volta sozinha em 10 s.",
        "Pulsa A para aplicar. Si la imagen no se ve bien, vuelve sola en 10 s.";
    PictureRefused: "The display did not accept it, so everything is as before.",
        "A tela não aceitou, então tudo ficou como antes.",
        "La pantalla no lo aceptó, así que todo sigue como antes.";
    OnlyWhileOpen: "Windows goes back to its own settings when you leave the launcher.",
        "Ao sair do launcher, o Windows volta para as configurações dele.",
        "Al salir del launcher, Windows vuelve a sus propios ajustes.";
    CloseGameToChoose: "Close the game to change the picture.",
        "Feche o jogo para mudar a imagem.",
        "Cierra el juego para cambiar la imagen.";
    ConnectToChoose: "Connect this display to choose its picture.",
        "Conecte esta tela para escolher a imagem dela.",
        "Conecta esta pantalla para elegir su imagen.";
    StreamedPicture: "The program that streams this display takes care of its picture.",
        "O programa que transmite esta tela cuida da imagem dela.",
        "El programa que transmite esta pantalla se encarga de su imagen.";
    ConnectedNow: "Connected now", "Conectada agora", "Conectada ahora";
    NewDisplays:
        "New displays are added here by themselves. On any of them, a tap on the Xbox button \
         opens the launcher.",
        "Telas novas entram aqui sozinhas. Em qualquer uma, um toque no botão Xbox abre o \
         launcher.",
        "Las pantallas nuevas se añaden aquí solas. En cualquiera de ellas, un toque en el botón \
         Xbox abre el launcher.";

    All: "All", "Todos", "Todos";
    Programs: "PC programs", "Programas do PC", "Programas del PC";
    New: "New", "Novo", "Nuevo";
    Remove: "Remove", "Tirar", "Quitar";
    Show: "Show", "Mostrar", "Mostrar";
    Category: "Category", "Categoria", "Categoría";
    Search: "Search", "Buscar", "Buscar";
    AddGame: "Add game", "Adicionar jogo", "Añadir juego";
    Done: "Done", "Concluir", "Listo";
    Searching: "Searching for games", "Buscando jogos", "Buscando juegos";
    WhereItSearches: "Start menu, installed programs and the game folders of each drive.",
        "Menu Iniciar, programas instalados e as pastas de jogos de cada disco.",
        "Menú Inicio, programas instalados y las carpetas de juegos de cada disco.";
    NothingNew: "No new games found", "Nenhum jogo novo encontrado",
        "No se encontraron juegos nuevos";

    ChooseDrive: "Choose a drive", "Escolha um disco", "Elige un disco";
    PreviousFolder: "Previous folder", "Pasta anterior", "Carpeta anterior";
    Program: "Program", "Programa", "Programa";
    Game: "Game", "Jogo", "Juego";
    Uninstaller: "Uninstaller", "Desinstalador", "Desinstalador";
    Open: "Open", "Abrir", "Abrir";
    Quit: "Quit", "Encerrar", "Cerrar";
    Add: "Add", "Adicionar", "Añadir";
    Back: "Back", "Voltar", "Volver";
    ImagesFound: "Name and images found", "Nome e imagens encontrados",
        "Nombre e imágenes encontrados";
    NoImages: "No images found", "Nenhuma imagem encontrada", "No se encontraron imágenes";
    Added: "Added to the launcher", "Adicionado ao launcher", "Añadido al launcher";
    AddedWithoutImages: "Added without images. No game with this name was found",
        "Adicionado sem imagens. Nenhum jogo com esse nome foi encontrado",
        "Añadido sin imágenes. No se encontró ningún juego con ese nombre";
    PlayNow: "Play now", "Jogar agora", "Jugar ahora";
    BackToGames: "Back to the games", "Voltar aos jogos", "Volver a los juegos";

    Options: "Options", "Opções", "Opciones";
    Settings: "Settings", "Configurações", "Ajustes";

    XboxController: "Xbox controller", "Controle Xbox", "Mando Xbox";
    Wireless: "Wireless", "Sem fio", "Inalámbrico";
    NoController: "No controller", "Nenhum controle", "Ningún mando";
    PressItsButton: "Press its center button to connect.",
        "Aperte o botão central dele para conectar.", "Pulsa su botón central para conectarlo.";
    Battery: "Battery", "Bateria", "Batería";
    AlmostEmpty: "Almost empty", "Quase vazia", "Casi vacía";
    Low: "Low", "Baixa", "Baja";
    Medium: "Medium", "Média", "Media";
    High: "High", "Alta", "Alta";
    Drift: "Stick drift", "Folga dos analógicos", "Deriva de los sticks";
    ThisSession: "This session", "Nesta sessão", "Esta sesión";
    LowBattery: "Controller battery almost empty", "Bateria do controle quase vazia",
        "Batería del mando casi vacía";
    SettingsLost: "The settings file had an error. The original settings are back",
        "O arquivo de configurações tinha um erro. As originais voltaram",
        "El archivo de ajustes tenía un error. Han vuelto los originales";
    LowBatteryPlugIn: "Controller battery almost empty. Plug it in soon",
        "Bateria do controle quase vazia. Conecte o cabo em breve",
        "Batería del mando casi vacía. Conecta el cable pronto";
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_text_has_a_line_break_or_double_spaces() {
        for language in [Language::English, Language::Portuguese, Language::Spanish] {
            for label in Label::ALL {
                let text = label.text(language);
                assert!(!text.is_empty() && !text.contains("  ") && !text.contains('\n'));
            }
        }
        assert_eq!(
            Label::Mouse.text(Language::Spanish),
            "Minimizar al mover el ratón"
        );
    }
}
