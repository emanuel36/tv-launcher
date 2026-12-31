//! The names of the parts of the PC, as short as people say them.

/// The line with what the PC has. What is not known stays out of it.
pub fn line(processor_name: &str, graphics_name: &str, memory_gb: u64) -> String {
    let memory = match memory_gb {
        0 => String::new(),
        size => format!("{size} GB"),
    };
    let parts = [processor(processor_name), graphics(graphics_name), memory];
    let known: Vec<String> = parts.into_iter().filter(|it| !it.is_empty()).collect();
    known.join(" · ")
}

/// Such as `Ryzen 3 3300X`, from the name that the processor gives itself.
fn processor(name: &str) -> String {
    let name = without_marks(name);
    // What comes after these is the speed, or the graphics that it has inside.
    let is_name = |word: &&str| !["@", "w/", "with"].contains(word);
    let words = name.split_whitespace().take_while(is_name);
    let is_said = |word: &&str| {
        let is_generation = *word == "Gen" || word.ends_with("th") || word.ends_with("rd");
        let word = word.to_lowercase();
        let is_cores = word.ends_with("-core") || word.ends_with("-cores");
        !is_generation && !is_cores && !["amd", "intel", "cpu", "processor"].contains(&&*word)
    };
    words.filter(is_said).collect::<Vec<_>>().join(" ")
}

/// Such as `GTX 1660 SUPER`, from the name that its driver gives.
fn graphics(name: &str) -> String {
    let name = without_marks(name);
    let unsaid = ["NVIDIA", "GeForce", "AMD", "Intel", "Laptop", "GPU"];
    let words = name.split_whitespace();
    let words = words.filter(|word| !unsaid.contains(word));
    words.collect::<Vec<_>>().join(" ")
}

fn without_marks(name: &str) -> String {
    ["(R)", "(r)", "(TM)", "(tm)"]
        .iter()
        .fold(name.to_owned(), |name, mark| name.replace(mark, ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processors_lose_what_nobody_says() {
        let short = [
            (
                "AMD Ryzen 3 3300X 4-Core Processor             ",
                "Ryzen 3 3300X",
            ),
            ("AMD Ryzen 9 5950X 16-Core Processor", "Ryzen 9 5950X"),
            ("AMD Ryzen 5 3600 Six-Core Processor", "Ryzen 5 3600"),
            (
                "AMD Ryzen 7 7840HS w/ Radeon 780M Graphics",
                "Ryzen 7 7840HS",
            ),
            (
                "AMD Ryzen 5 3400G with Radeon Vega Graphics",
                "Ryzen 5 3400G",
            ),
            ("Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz", "Core i7-9700K"),
            ("12th Gen Intel(R) Core(TM) i5-12400F", "Core i5-12400F"),
            ("Intel(R) Core(TM) Ultra 7 265K", "Core Ultra 7 265K"),
            (
                "Intel(R) Xeon(R) CPU E5-2680 v4 @ 2.40GHz",
                "Xeon E5-2680 v4",
            ),
            ("Intel(R) Core(TM) i7 CPU 920 @ 2.67GHz", "Core i7 920"),
            ("AMD FX(tm)-8350 Eight-Core Processor", "FX-8350"),
            (
                "AMD Ryzen Threadripper PRO 3955WX 16-Cores",
                "Ryzen Threadripper PRO 3955WX",
            ),
            ("Something Else 9", "Something Else 9"),
        ];
        for (name, expected) in short {
            assert_eq!(processor(name), expected);
        }
    }

    #[test]
    fn graphics_cards_lose_what_nobody_says() {
        let short = [
            ("NVIDIA GeForce GTX 1660 SUPER", "GTX 1660 SUPER"),
            ("NVIDIA GeForce RTX 4070 Laptop GPU", "RTX 4070"),
            ("AMD Radeon RX 6700 XT", "Radeon RX 6700 XT"),
            ("AMD Radeon(TM) Graphics", "Radeon Graphics"),
            ("Intel(R) UHD Graphics 630", "UHD Graphics 630"),
            ("Intel(R) Arc(TM) A770 Graphics", "Arc A770 Graphics"),
        ];
        for (name, expected) in short {
            assert_eq!(graphics(name), expected);
        }
    }

    #[test]
    fn what_is_not_known_stays_out() {
        let name = [
            "AMD Ryzen 3 3300X 4-Core Processor",
            "NVIDIA GeForce GTX 1660 SUPER",
        ];
        let all = "Ryzen 3 3300X · GTX 1660 SUPER · 16 GB";
        assert_eq!(line(name[0], name[1], 16), all);
        assert_eq!(line("", name[1], 0), "GTX 1660 SUPER");
        assert_eq!(line("", " ", 0), "");
    }
}
