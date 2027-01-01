//! Finds the folder where the agents of a project start.
//!
//! In this order: the folder of the project in the settings, a git clone of the project in one of the
//! usual folders, the folder for other projects in the settings, and the SXP workspace. It reads `.git/config` itself and keeps no sign-in of an address.

use std::path::{Path, PathBuf};

use xtstack_core::connectors::provider::{Provider, place_name};
use xtstack_core::runs::project_folder::{is_origin, is_origin_of_org, origin_in};
use xtstack_core::runs::run_model::RunPlace;

/// Folders in the home folder that hold projects. The home folder itself is not searched: macOS asks
/// the user before an app may read some folders in it.
const PARENTS: [&str; 8] = ["coding", "code", "dev", "projects", "Projects", "src", "repos", "Developer"];

pub(crate) struct GitClone {
    folder: PathBuf,
    origin: String,
}

fn clones_in(parent: &Path) -> Vec<GitClone> {
    let Ok(entries) = std::fs::read_dir(parent) else { return Vec::new() };
    let mut folders: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    folders.sort();
    folders
        .into_iter()
        .filter_map(|folder| Some(GitClone { origin: origin_in(&std::fs::read_to_string(folder.join(".git/config")).ok()?)?, folder }))
        .collect()
}

pub(crate) fn clones(home: &Path) -> Vec<GitClone> {
    // `projects` and `Projects` can be the same folder.
    let mut parents: Vec<PathBuf> = PARENTS.iter().filter_map(|name| home.join(name).canonicalize().ok()).collect();
    parents.sort();
    parents.dedup();
    parents.iter().flat_map(|parent| clones_in(parent)).collect()
}

fn is_workspace(folder: &Path) -> bool {
    folder.join("apps/TMRW-XP-POC").is_dir()
}

/// The SXP workspace holds its clones in `apps`. It serves the projects of their organization. When
/// no clone tells its organization, it serves each Azure DevOps project.
fn workspace(place: &RunPlace, home: &Path) -> Option<PathBuf> {
    if Provider::of(&place.org) != Provider::AzureDevOps {
        return None;
    }
    let parents = ["", "coding", "code", "dev", "projects", "Projects"].map(|name| home.join(name));
    let folder = parents.iter().map(|parent| parent.join("SXP")).find(|folder| is_workspace(folder))?;
    let apps = clones_in(&folder.join("apps"));
    (apps.is_empty() || apps.iter().any(|app| is_origin_of_org(&app.origin, &place.org))).then_some(folder)
}

/// `None`: the user typed nothing.
fn typed(text: &str, home: &Path) -> Option<Result<PathBuf, String>> {
    let text = Some(text.trim()).filter(|text| !text.is_empty())?;
    let folder = text.strip_prefix("~/").map_or_else(|| PathBuf::from(text), |rest| home.join(rest));
    Some(if folder.is_dir() { Ok(folder) } else { Err(format!("{text} is not a folder.")) })
}

pub(crate) fn folder_for(place: &RunPlace, home: &Path, clones: &[GitClone]) -> Result<PathBuf, String> {
    if let Some(own) = typed(&place.folder, home) {
        return own;
    }
    let other = typed(&place.other_folder, home);
    let name = place_name(&place.org, &place.project);
    let found: Vec<&Path> = clones.iter().filter(|clone| is_origin(&clone.origin, place)).map(|clone| clone.folder.as_path()).collect();
    match (found.as_slice(), other) {
        ([one], _) => Ok(one.to_path_buf()),
        (_, Some(other)) => other,
        ([], _) => workspace(place, home).ok_or(format!("The folder of {name} was not found. Set it in Settings, Tasks.")),
        (many, _) => {
            let names: Vec<String> = many.iter().map(|folder| folder.display().to_string()).collect();
            Err(format!("{name} is in more than one folder: {}. Set one in Settings, Tasks.", names.join(", ")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> Home {
            let root = std::env::temp_dir().join(format!("xtstack-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            Home(root.canonicalize().unwrap())
        }

        fn clone(&self, folder: &str, origin: &str) -> PathBuf {
            let folder = self.0.join(folder);
            std::fs::create_dir_all(folder.join(".git")).unwrap();
            std::fs::write(folder.join(".git/config"), format!("[remote \"origin\"]\n\turl = {origin}\n")).unwrap();
            folder
        }

        fn find(&self, org: &str, project: &str, folder: &str) -> Result<PathBuf, String> {
            let place = RunPlace { org: org.into(), project: project.into(), folder: folder.into(), ..RunPlace::default() };
            folder_for(&place, &self.0, &clones(&self.0))
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_typed_folder_must_exist() {
        let home = Home::new("typed");
        std::fs::create_dir_all(home.0.join("work")).unwrap();
        assert_eq!(home.find("contoso", "Alpha", " ~/work "), Ok(home.0.join("work")));
        assert_eq!(home.find("contoso", "Alpha", "~/gone"), Err("~/gone is not a folder.".into()));
    }

    #[test]
    fn a_project_starts_in_its_own_clone() {
        let home = Home::new("clones");
        let page = home.clone("coding/page", "git@github.com:octo/page.git");
        let alpha = home.clone("Projects/alpha", "https://contoso@dev.azure.com/contoso/Alpha/_git/web");
        assert_eq!(home.find("github:octo/page", "page", ""), Ok(page));
        assert_eq!(home.find("contoso", "Alpha", ""), Ok(alpha));
        let none = home.find("github:octo/other", "other", "").unwrap_err();
        assert!(none.contains("octo/other") && none.contains("Settings"), "{none}");
        home.clone("dev/again", "https://github.com/octo/page");
        assert!(home.find("github:octo/page", "page", "").unwrap_err().contains("more than one folder"));
    }

    #[test]
    fn a_clone_goes_before_the_folder_for_other_projects() {
        let home = Home::new("others");
        let page = home.clone("coding/page", "git@github.com:octo/page.git");
        let place = |org: &str, project: &str| RunPlace {
            org: org.into(),
            project: project.into(),
            other_folder: "~/coding".into(),
            ..RunPlace::default()
        };
        let find = |place: &RunPlace| folder_for(place, &home.0, &clones(&home.0));
        assert_eq!(find(&place("github:octo/page", "page")), Ok(page));
        assert_eq!(find(&place("contoso", "Alpha")), Ok(home.0.join("coding")));
        home.clone("dev/again", "https://github.com/octo/page");
        assert_eq!(find(&place("github:octo/page", "page")), Ok(home.0.join("coding")), "two clones: the setting decides");
    }

    #[test]
    fn the_sxp_workspace_serves_only_its_organization() {
        let home = Home::new("sxp");
        let sxp = home.0.join("coding/SXP");
        std::fs::create_dir_all(sxp.join("apps/TMRW-XP-POC")).unwrap();
        assert_eq!(home.find("contoso", "Items", ""), Ok(sxp.clone()), "no clone tells the organization");
        home.clone("coding/SXP/apps/TMRW-XP-POC", "git@ssh.dev.azure.com:v3/contoso/Alpha/web");
        assert_eq!(home.find("Contoso", "Items", ""), Ok(sxp));
        assert!(home.find("fabrikam", "Items", "").is_err());
        assert!(home.find("github:octo/page", "page", "").is_err());
    }
}
