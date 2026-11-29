#[cfg(test)]
mod git_boost_tests {
    use std::fs;
    use std::path::Path;
    use std::process::Command;
    use tempfile::tempdir;
    use yek::{config::YekConfig, models::ProcessedFile, serialize_repo};

    const OLD_COMMIT_DATE: &str = "2020-01-01T00:00:00+0000";
    const NEW_COMMIT_DATE: &str = "2024-01-01T00:00:00+0000";

    fn git(repo: &Path, args: &[&str], date: &str) {
        let status = Command::new("git")
            .args(args)
            .current_dir(repo)
            .env("GIT_AUTHOR_NAME", "Test")
            .env("GIT_AUTHOR_EMAIL", "test@example.com")
            .env("GIT_COMMITTER_NAME", "Test")
            .env("GIT_COMMITTER_EMAIL", "test@example.com")
            .env("GIT_AUTHOR_DATE", date)
            .env("GIT_COMMITTER_DATE", date)
            .status()
            .expect("git must be installed to run these tests");
        assert!(status.success(), "git {:?} failed", args);
    }

    /// Commits `old` in 2020 and `new` in 2024, both under `subdir` of a fresh repo.
    fn repo_with_old_and_new_file(repo: &Path, subdir: &str, old: &str, new: &str) {
        let dir = repo.join(subdir);
        fs::create_dir_all(&dir).unwrap();
        git(repo, &["init", "-q"], OLD_COMMIT_DATE);

        fs::write(dir.join(old), "old content").unwrap();
        git(repo, &["add", "."], OLD_COMMIT_DATE);
        git(repo, &["commit", "-q", "-m", "old"], OLD_COMMIT_DATE);

        fs::write(dir.join(new), "new content").unwrap();
        git(repo, &["add", "."], NEW_COMMIT_DATE);
        git(repo, &["commit", "-q", "-m", "new"], NEW_COMMIT_DATE);
    }

    fn config_for(input: &Path, git_boost_max: Option<i32>) -> YekConfig {
        let mut config = YekConfig::extend_config_with_defaults(
            vec![input.to_string_lossy().to_string()],
            std::env::temp_dir().to_string_lossy().to_string(),
        );
        config.git_boost_max = git_boost_max;
        config
    }

    fn priority_of(files: &[ProcessedFile], rel_path: &str) -> i32 {
        files
            .iter()
            .find(|f| f.rel_path == rel_path)
            .unwrap_or_else(|| panic!("{rel_path} missing from output"))
            .priority
    }

    #[test]
    fn recently_committed_file_gets_higher_priority_than_old_file() {
        let repo = tempdir().unwrap();
        // `a_new` sorts before `z_old` by name, so only the boost can put it last.
        repo_with_old_and_new_file(repo.path(), ".", "z_old.txt", "a_new.txt");

        let (output, files) = serialize_repo(&config_for(repo.path(), Some(100))).unwrap();

        assert_eq!(
            priority_of(&files, "a_new.txt") - priority_of(&files, "z_old.txt"),
            100
        );
        let old_pos = output.find("z_old.txt").unwrap();
        let new_pos = output.find("a_new.txt").unwrap();
        assert!(
            old_pos < new_pos,
            "the recently changed file must come last in the output"
        );
    }

    #[test]
    fn boost_applies_when_input_is_a_subdirectory_of_the_repo() {
        let repo = tempdir().unwrap();
        repo_with_old_and_new_file(repo.path(), "pkg", "z_old.txt", "a_new.txt");

        let (_, files) = serialize_repo(&config_for(&repo.path().join("pkg"), Some(100))).unwrap();

        assert_eq!(
            priority_of(&files, "a_new.txt") - priority_of(&files, "z_old.txt"),
            100
        );
    }

    #[test]
    fn zero_git_boost_max_leaves_priorities_equal() {
        let repo = tempdir().unwrap();
        repo_with_old_and_new_file(repo.path(), ".", "z_old.txt", "a_new.txt");

        let (_, files) = serialize_repo(&config_for(repo.path(), Some(0))).unwrap();

        assert_eq!(
            priority_of(&files, "a_new.txt"),
            priority_of(&files, "z_old.txt")
        );
    }

    #[test]
    fn cli_puts_recently_committed_file_last_without_any_config() {
        let repo = tempdir().unwrap();
        repo_with_old_and_new_file(repo.path(), ".", "z_old.txt", "a_new.txt");

        let output = assert_cmd::Command::cargo_bin("yek")
            .unwrap()
            .current_dir(repo.path())
            .arg(".")
            .output()
            .unwrap();
        let stdout = String::from_utf8(output.stdout).unwrap();

        let old_pos = stdout.find(">>>> z_old.txt").expect("z_old.txt missing");
        let new_pos = stdout.find(">>>> a_new.txt").expect("a_new.txt missing");
        assert!(
            old_pos < new_pos,
            "the recently changed file must come last, got:\n{stdout}"
        );
    }

    #[test]
    fn directory_without_git_history_gets_no_boost() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("one.txt"), "1").unwrap();
        fs::write(dir.path().join("two.txt"), "2").unwrap();

        let (_, files) = serialize_repo(&config_for(dir.path(), Some(100))).unwrap();

        assert_eq!(
            priority_of(&files, "one.txt"),
            priority_of(&files, "two.txt")
        );
    }
}
