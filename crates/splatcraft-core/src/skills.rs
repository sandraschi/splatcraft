//! Bundled skills (`skills/<name>/SKILL.md`), compiled in. The chat dock uses
//! them as part of its prompt (CRAFT_SKILLS_AND_CHAT_STANDARD section 2).

pub struct Skill {
    pub name: &'static str,
    pub text: &'static str,
}

pub static SKILLS: &[Skill] = &[Skill {
    name: "splatcraft-workflow",
    text: include_str!("../../../skills/splatcraft-workflow/SKILL.md"),
}];

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn skills_are_all_bundled_and_name_only_real_tools() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills");
        let mut folders: Vec<String> = std::fs::read_dir(root)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        folders.sort();
        let names: Vec<&str> = SKILLS.iter().map(|s| s.name).collect();
        assert_eq!(folders, names);

        let list = crate::tools::tools_list();
        let tools: Vec<&str> = list
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        for s in SKILLS {
            assert!(s.text.len() <= 12_000, "{} is too long", s.name);
            assert!(s.text.contains(&format!("name: {}\n", s.name)));
            for word in s
                .text
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            {
                if word.starts_with("splat_") {
                    assert!(tools.contains(&word), "{}: no tool {word}", s.name);
                }
            }
        }
    }
}
