#![cfg(unix)]

// Keep the descriptor helpers private while testing their race guards.
mod paths {
    include!("../src/paths.rs");

    mod tests {

        use std::fs;
        use std::path::{Path, PathBuf};
        use std::sync::atomic::{AtomicUsize, Ordering};

        use super::{Limits, Note, PathError, Root};

        #[cfg(target_vendor = "apple")]
        #[test]
        fn mount_checks_reject_other_filesystems_or_mountpoints_even_with_same_device() {
            let fx = Fixture::new();
            let fd = Root::bind(fx.path()).unwrap().reopen().unwrap();
            let before = rustix::fs::fstatfs(&fd).unwrap();
            let mut after = rustix::fs::fstatfs(&fd).unwrap();
            assert!(super::same_mount(&before, &after));
            after.f_mntonname[0] ^= 1;
            assert!(!super::same_mount(&before, &after));
            let mut after = rustix::fs::fstatfs(&fd).unwrap();
            after.f_mntfromname[0] ^= 1;
            assert!(!super::same_mount(&before, &after));
        }

        #[test]
        fn descriptors_are_nonblocking_before_a_replaced_regular_file_is_validated() {
            use std::os::fd::AsFd;
            let fx = Fixture::new();
            fx.write("note.md", "original");
            let parent = Root::bind(fx.path()).unwrap().reopen().unwrap();
            let before =
                rustix::fs::statat(&parent, c"note.md", rustix::fs::AtFlags::SYMLINK_NOFOLLOW)
                    .unwrap();
            let opened =
                super::open_entry(parent.as_fd(), c"note.md", &before, super::NOTE).unwrap();
            assert!(
                rustix::fs::fcntl_getfl(&opened)
                    .unwrap()
                    .contains(rustix::fs::OFlags::NONBLOCK)
            );
            fs::rename(fx.path().join("note.md"), fx.path().join("original.md")).unwrap();
            assert!(
                std::process::Command::new("mkfifo")
                    .arg(fx.path().join("note.md"))
                    .status()
                    .unwrap()
                    .success()
            );
            assert!(matches!(
                super::open_entry(parent.as_fd(), c"note.md", &before, super::NOTE),
                Err(PathError::SourceChanged)
            ));
        }

        #[test]
        fn unreadable_content_aborts_scan_instead_of_returning_a_partial_index() {
            use std::os::unix::fs::PermissionsExt;
            let fx = Fixture::new();
            fx.write("good.md", "good");
            fx.write("private.md", "not readable");
            let root = Root::bind(fx.path()).unwrap();
            let path = fx.path().join("private.md");
            fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
            let scan = root.scan();
            let read = root.read("private.md");
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            assert_eq!(scan, Err(PathError::Storage));
            assert_eq!(read, Err(PathError::Storage));
            assert_eq!(root.scan().unwrap().notes.len(), 2);
        }

        #[test]
        fn unreadable_subdirectories_abort_scan_instead_of_hiding_notes() {
            use std::os::unix::fs::PermissionsExt;
            let fx = Fixture::new();
            fx.write("private/note.md", "not readable");
            let root = Root::bind(fx.path()).unwrap();
            let path = fx.path().join("private");
            fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
            let scan = root.scan();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            assert_eq!(scan, Err(PathError::Storage));
        }

        #[test]
        fn missing_sources_are_distinct_from_an_unavailable_root() {
            let fx = Fixture::new();
            fx.write("root/note.md", "original");
            let root = Root::bind(&fx.path().join("root")).unwrap();
            fs::remove_file(fx.path().join("root/note.md")).unwrap();
            assert_eq!(root.read("note.md"), Err(PathError::SourceChanged));
            fs::remove_dir(fx.path().join("root")).unwrap();
            assert_eq!(root.ensure_available(), Err(PathError::FolderUnavailable));
            assert_eq!(root.read("note.md"), Err(PathError::FolderUnavailable));
            assert_eq!(root.scan(), Err(PathError::FolderUnavailable));
        }

        #[test]
        fn scan_and_reads_leave_all_synthetic_source_bytes_and_entries_unchanged() {
            use std::collections::BTreeMap;
            fn snapshot(path: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
                let mut files = BTreeMap::new();
                for entry in fs::read_dir(path).unwrap() {
                    let entry = entry.unwrap();
                    let kind = entry.file_type().unwrap();
                    let file = entry.path();
                    if kind.is_dir() {
                        files.insert(file.clone(), Vec::new());
                        files.extend(snapshot(&file));
                    } else if kind.is_symlink() {
                        files.insert(
                            file,
                            fs::read_link(entry.path())
                                .unwrap()
                                .as_os_str()
                                .as_encoded_bytes()
                                .to_vec(),
                        );
                    } else {
                        files.insert(file.clone(), fs::read(file).unwrap());
                    }
                }
                files
            }
            let fx = Fixture::new();
            fx.write("a.md", "# Ação <a href=\"file://synthetic\">literal</a>");
            fx.write("folder/b.MD", "# B\n\ntext");
            fx.write(".hidden/skipped.md", "unchanged");
            fx.write("ignored.dat", [0, 1, 255]);
            fs::hard_link(fx.path().join("a.md"), fx.path().join("hard.md")).unwrap();
            std::os::unix::fs::symlink(fx.path().join("folder"), fx.path().join("alias")).unwrap();
            let before = snapshot(fx.path());
            let root = Root::bind(fx.path()).unwrap();
            for _ in 0..2 {
                let scan = root.scan().unwrap();
                assert_eq!(scan.notes.len(), 1);
                assert_eq!(
                    root.read(&scan.notes[0].relative_path).unwrap(),
                    scan.notes[0].text
                );
            }
            assert_eq!(snapshot(fx.path()), before);
        }

        #[test]
        fn restores_only_the_persisted_canonical_root_identity() {
            use std::os::unix::fs::MetadataExt;
            let fx = Fixture::new();
            fx.write("note.md", "safe");
            let root = Root::bind(fx.path()).unwrap();
            let metadata = fs::metadata(fx.path()).unwrap();
            assert_eq!(root.identity().dev, metadata.dev());
            assert_eq!(root.identity().ino, metadata.ino());
            let restored = Root::restore(root.canonical_path(), root.identity()).unwrap();
            assert_eq!(restored.ensure_available(), Ok(()));
            assert_eq!(restored.read("note.md").unwrap(), "safe");
            for identity in [
                super::Identity {
                    dev: root.identity().dev ^ 1,
                    ..root.identity()
                },
                super::Identity {
                    ino: root.identity().ino ^ 1,
                    ..root.identity()
                },
            ] {
                assert!(matches!(
                    Root::restore(root.canonical_path(), identity),
                    Err(PathError::FolderUnavailable)
                ));
            }
            assert!(Root::restore(Path::new("relative"), root.identity()).is_err());
            let noncanonical = PathBuf::from(format!("{}/./", root.canonical_path().display()));
            assert!(Root::restore(&noncanonical, root.identity()).is_err());
        }

        #[test]
        fn reader_depth_is_bounded_like_scan_depth() {
            let fx = Fixture::new();
            let boundary = format!("{}note.md", "d/".repeat(31));
            let too_deep = format!("d/{boundary}");
            fx.write(&boundary, "boundary");
            fx.write(&too_deep, "too deep");
            let root = Root::bind(fx.path()).unwrap();
            assert_eq!(root.read(&boundary).unwrap(), "boundary");
            assert_eq!(root.read(&too_deep), Err(PathError::Validation));
        }

        #[test]
        fn trailing_separators_do_not_turn_selected_symlinks_into_directories() {
            let fx = Fixture::new();
            fx.write("real/note.md", "safe");
            std::os::unix::fs::symlink(fx.path().join("real"), fx.path().join("link")).unwrap();
            for suffix in ["link/", "link/.", "link///"] {
                assert!(matches!(
                    Root::bind(&fx.path().join(suffix)),
                    Err(PathError::FolderUnavailable)
                ));
            }
        }

        #[test]
        fn opening_a_stale_file_or_directory_snapshot_rejects_the_replacement() {
            use super::{DIRECTORY, NOTE, open_entry};
            use std::os::fd::AsFd;
            for is_directory in [false, true] {
                let fx = Fixture::new();
                if is_directory {
                    fs::create_dir(fx.path().join("entry.md")).unwrap();
                } else {
                    fx.write("entry.md", "original");
                }
                let root = Root::bind(fx.path()).unwrap();
                let parent = root.reopen().unwrap();
                let name = c"entry.md";
                let before =
                    rustix::fs::statat(&parent, name, rustix::fs::AtFlags::SYMLINK_NOFOLLOW)
                        .unwrap();
                fs::rename(fx.path().join("entry.md"), fx.path().join("moved.md")).unwrap();
                if is_directory {
                    fs::create_dir(fx.path().join("entry.md")).unwrap();
                } else {
                    fx.write("entry.md", "replacement");
                }
                let flags = if is_directory { DIRECTORY } else { NOTE };
                assert!(matches!(
                    open_entry(parent.as_fd(), name, &before, flags),
                    Err(PathError::SourceChanged)
                ));
            }
        }

        #[test]
        fn snapshot_checks_reject_a_changed_device() {
            use std::os::fd::AsFd;
            let fx = Fixture::new();
            fx.write("note.md", "original");
            let parent = Root::bind(fx.path()).unwrap().reopen().unwrap();
            let mut before =
                rustix::fs::statat(&parent, c"note.md", rustix::fs::AtFlags::SYMLINK_NOFOLLOW)
                    .unwrap();
            before.st_dev ^= 1;
            assert!(super::open_entry(parent.as_fd(), c"note.md", &before, super::NOTE).is_err());
        }

        #[test]
        fn an_opened_file_or_directory_moved_away_is_not_a_valid_source() {
            use std::os::fd::AsFd;
            for is_directory in [false, true] {
                let fx = Fixture::new();
                if is_directory {
                    fs::create_dir(fx.path().join("entry.md")).unwrap();
                } else {
                    fx.write("entry.md", "original");
                }
                let parent = Root::bind(fx.path()).unwrap().reopen().unwrap();
                let before =
                    rustix::fs::statat(&parent, c"entry.md", rustix::fs::AtFlags::SYMLINK_NOFOLLOW)
                        .unwrap();
                let flags = if is_directory {
                    super::DIRECTORY
                } else {
                    super::NOTE
                };
                let opened =
                    super::open_entry(parent.as_fd(), c"entry.md", &before, flags).unwrap();
                fs::rename(fx.path().join("entry.md"), fx.path().join("moved.md")).unwrap();
                if is_directory {
                    fs::create_dir(fx.path().join("entry.md")).unwrap();
                } else {
                    fx.write("entry.md", "replacement");
                }
                assert_eq!(
                    super::verify_entry(parent.as_fd(), c"entry.md", &before, opened.as_fd()),
                    Err(PathError::SourceChanged)
                );
            }
        }

        #[test]
        fn a_file_changed_or_hardlinked_after_open_is_rejected() {
            use std::os::fd::AsFd;
            for hardlink in [false, true] {
                let fx = Fixture::new();
                fx.write("note.md", "original");
                let parent = Root::bind(fx.path()).unwrap().reopen().unwrap();
                let before =
                    rustix::fs::statat(&parent, c"note.md", rustix::fs::AtFlags::SYMLINK_NOFOLLOW)
                        .unwrap();
                let opened =
                    super::open_entry(parent.as_fd(), c"note.md", &before, super::NOTE).unwrap();
                if hardlink {
                    fs::hard_link(fx.path().join("note.md"), fx.path().join("copy.md")).unwrap();
                } else {
                    fx.write("note.md", "modified");
                    let file = fs::File::options()
                        .write(true)
                        .open(fx.path().join("note.md"))
                        .unwrap();
                    file.set_times(fs::FileTimes::new().set_modified(std::time::UNIX_EPOCH))
                        .unwrap();
                }
                assert_eq!(
                    super::verify_entry(parent.as_fd(), c"note.md", &before, opened.as_fd()),
                    Err(PathError::SourceChanged)
                );
            }
        }

        #[test]
        fn production_scan_limits_match_the_contract() {
            assert_eq!(Limits::DEFAULT.entries, 25_000);
            assert_eq!(Limits::DEFAULT.depth, 32);
            assert_eq!(Limits::DEFAULT.notes, 1_000);
            assert_eq!(Limits::DEFAULT.total_bytes, 32 * 1024 * 1024);
        }

        #[test]
        fn entry_limit_counts_ignored_entries_and_accepts_the_boundary() {
            let fx = Fixture::new();
            fx.write("one.txt", "ignored");
            fx.write("two.txt", "ignored");
            let root = Root::bind(fx.path()).unwrap();
            let limits = Limits {
                entries: 2,
                ..Limits::DEFAULT
            };
            assert_eq!(root.scan_with_limits(limits).unwrap().skipped_count, 2);
            fx.write("three.txt", "ignored");
            assert_eq!(root.scan_with_limits(limits), Err(PathError::IndexLimit));
        }

        #[test]
        fn depth_limit_counts_relative_components_and_accepts_the_boundary() {
            let fx = Fixture::new();
            fx.write("a/b.md", "boundary");
            let root = Root::bind(fx.path()).unwrap();
            let limits = Limits {
                depth: 2,
                ..Limits::DEFAULT
            };
            assert_eq!(root.scan_with_limits(limits).unwrap().notes.len(), 1);
            fx.write("a/b/c.md", "too deep");
            assert_eq!(root.scan_with_limits(limits), Err(PathError::IndexLimit));
        }

        #[test]
        fn eligible_note_limit_is_inclusive_and_failure_returns_no_partial_scan() {
            let fx = Fixture::new();
            fx.write("one.md", "one");
            fx.write("invalid.md", [0xff]);
            fx.write("ignored.txt", "ignored");
            let root = Root::bind(fx.path()).unwrap();
            let limits = Limits {
                notes: 1,
                ..Limits::DEFAULT
            };
            assert_eq!(root.scan_with_limits(limits).unwrap().notes.len(), 1);
            fx.write("two.md", "two");
            assert_eq!(root.scan_with_limits(limits), Err(PathError::IndexLimit));
            assert_eq!(fs::read(fx.path().join("one.md")).unwrap(), b"one");
        }

        #[test]
        fn total_byte_limit_counts_utf8_bytes_and_accepts_the_boundary() {
            let fx = Fixture::new();
            fx.write("one.md", "é");
            let root = Root::bind(fx.path()).unwrap();
            let limits = Limits {
                total_bytes: 2,
                ..Limits::DEFAULT
            };
            assert_eq!(root.scan_with_limits(limits).unwrap().notes.len(), 1);
            fx.write("two.md", "a");
            assert_eq!(root.scan_with_limits(limits), Err(PathError::IndexLimit));
        }

        #[test]
        fn scan_skips_excluded_trees_links_specials_and_non_utf8_names_or_text() {
            use std::ffi::OsStr;
            use std::os::unix::ffi::OsStrExt;
            use std::os::unix::net::UnixListener;

            let fx = Fixture::new();
            fx.write("good.md", "good");
            fx.write(".obsidian/hidden.md", "not visited");
            fx.write("nested/node_modules/ignored.md", "not visited");
            fx.write("hard.md", "hardlink");
            fs::hard_link(fx.path().join("hard.md"), fx.path().join("copy.md")).unwrap();
            fx.write("invalid.md", [0xff]);
            let invalid_name = match fs::write(
                fx.path().join(OsStr::from_bytes(b"invalid-\xff.md")),
                b"invalid name",
            ) {
                Ok(()) => 1,
                Err(error)
                    if error.raw_os_error() == Some(rustix::io::Errno::ILSEQ.raw_os_error()) =>
                {
                    0
                }
                Err(error) => panic!("creating synthetic filename: {error}"),
            };
            std::os::unix::fs::symlink(fx.path().join("good.md"), fx.path().join("link.md"))
                .unwrap();
            std::os::unix::fs::symlink(fx.path().join("nested"), fx.path().join("dir-link"))
                .unwrap();
            let _socket = UnixListener::bind(fx.path().join("socket.md")).unwrap();
            assert!(
                std::process::Command::new("mkfifo")
                    .arg(fx.path().join("pipe.md"))
                    .status()
                    .unwrap()
                    .success()
            );

            let root = Root::bind(fx.path()).unwrap();
            let scan = root
                .scan()
                .expect("excluded entries are not traversal failures");
            assert_eq!(
                scan.notes,
                vec![Note {
                    relative_path: "good.md".into(),
                    text: "good".into()
                }]
            );
            assert_eq!(scan.skipped_count, 9 + invalid_name);
            assert!(root.read("pipe.md").is_err());
            assert!(root.read("socket.md").is_err());
            assert!(root.read("invalid.md").is_err());
            assert!(root.read(".obsidian/hidden.md").is_err());
            assert!(root.read("nested/node_modules/ignored.md").is_err());
        }

        #[test]
        fn note_byte_cap_is_inclusive_and_applies_to_scan_and_reader() {
            let fx = Fixture::new();
            let at_limit = vec![b'a'; 256 * 1024];
            fx.write("boundary.md", &at_limit);
            fx.write("oversized.md", vec![b'b'; at_limit.len() + 1]);
            let root = Root::bind(fx.path()).unwrap();
            let scan = root.scan().unwrap();
            assert_eq!(scan.notes.len(), 1);
            assert_eq!(scan.notes[0].relative_path, "boundary.md");
            assert_eq!(scan.notes[0].text.as_bytes(), at_limit);
            assert_eq!(scan.skipped_count, 1);
            assert_eq!(root.read("boundary.md").unwrap().as_bytes(), at_limit);
            assert!(root.read("oversized.md").is_err());
        }

        #[test]
        fn scan_returns_sorted_utf8_relative_markdown_and_counts_ignored_entries() {
            let fx = Fixture::new();
            fx.write("z.md", "# Z");
            fx.write("nested/A.MD", "# Ação\ntext");
            fx.write("image.png", "ignored");
            let scan = Root::bind(fx.path()).unwrap().scan().unwrap();
            assert_eq!(
                scan.notes,
                vec![
                    Note {
                        relative_path: "nested/A.MD".into(),
                        text: "# Ação\ntext".into()
                    },
                    Note {
                        relative_path: "z.md".into(),
                        text: "# Z".into()
                    },
                ]
            );
            assert_eq!(scan.skipped_count, 1);
        }

        struct Fixture(PathBuf);

        impl Fixture {
            fn new() -> Self {
                static NEXT: AtomicUsize = AtomicUsize::new(0);
                let dir = std::env::temp_dir().join(format!(
                    "wb-paths-{}-{}-{}",
                    std::process::id(),
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_nanos(),
                    NEXT.fetch_add(1, Ordering::Relaxed),
                ));
                fs::create_dir(&dir).unwrap();
                Self(dir)
            }

            fn path(&self) -> &Path {
                &self.0
            }

            fn write(&self, relative: &str, content: impl AsRef<[u8]>) {
                let path = self.0.join(relative);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, content).unwrap();
            }
        }

        impl Drop for Fixture {
            fn drop(&mut self) {
                fs::remove_dir_all(&self.0).unwrap();
            }
        }

        #[test]
        fn read_rejects_absolute_parent_dot_empty_and_non_markdown_paths() {
            let fx = Fixture::new();
            fx.write("nested/inside.md", "inside");
            fx.write("note.txt", "not Markdown");
            let root = Root::bind(fx.path()).unwrap();
            let absolute = fx.path().join("nested/inside.md");
            for relative in [
                "",
                ".",
                "..",
                "nested/../note.txt",
                "./nested/inside.md",
                "nested//inside.md",
                "nested/inside.md/",
                "note.txt",
                "bad\0.md",
                absolute.to_str().unwrap(),
            ] {
                assert!(root.read(relative).is_err(), "accepted invalid path");
            }
        }

        #[test]
        fn read_rejects_hardlinked_files() {
            let fx = Fixture::new();
            fx.write("note.md", "private synthetic content");
            fs::hard_link(fx.path().join("note.md"), fx.path().join("alias.md")).unwrap();
            let root = Root::bind(fx.path()).unwrap();
            assert!(root.read("note.md").is_err());
            assert!(root.read("alias.md").is_err());
        }

        #[test]
        fn a_moved_or_replaced_root_never_serves_the_replacement() {
            let fx = Fixture::new();
            fx.write("root/note.md", "original");
            let root = Root::bind(&fx.path().join("root")).unwrap();
            fs::rename(fx.path().join("root"), fx.path().join("moved")).unwrap();
            fs::create_dir(fx.path().join("root")).unwrap();
            fx.write("root/note.md", "replacement");
            assert!(root.read("note.md").is_err());
            fs::remove_dir_all(fx.path().join("root")).unwrap();
            assert!(root.read("note.md").is_err());
        }

        #[test]
        fn selected_symlinks_are_rejected_but_ancestor_aliases_are_canonicalized() {
            let fx = Fixture::new();
            fx.write("real/root/note.md", "safe");
            std::os::unix::fs::symlink(fx.path().join("real"), fx.path().join("alias")).unwrap();
            std::os::unix::fs::symlink(
                fx.path().join("real/root"),
                fx.path().join("selected-link"),
            )
            .unwrap();
            assert!(Root::bind(&fx.path().join("selected-link")).is_err());
            let root = Root::bind(&fx.path().join("alias/root")).unwrap();
            assert_eq!(root.read("note.md").unwrap(), "safe");
        }

        #[test]
        fn read_rejects_symlinks_at_every_component_including_links_inside_the_root() {
            let fx = Fixture::new();
            fx.write("root/real/note.md", "inside");
            fx.write("outside/note.md", "outside");
            let root_path = fx.path().join("root");
            for (name, target) in [
                ("escape", fx.path().join("outside")),
                ("alias", root_path.join("real")),
                ("link.md", root_path.join("real/note.md")),
            ] {
                std::os::unix::fs::symlink(target, root_path.join(name)).unwrap();
            }
            let root = Root::bind(&root_path).unwrap();
            for relative in ["escape/note.md", "alias/note.md", "link.md"] {
                assert!(root.read(relative).is_err());
            }
        }

        #[test]
        fn rechecking_the_canonical_root_does_not_follow_replaced_ancestors() {
            let fx = Fixture::new();
            fx.write("parent/root/note.md", "original");
            let root = Root::bind(&fx.path().join("parent/root")).unwrap();
            fs::rename(fx.path().join("parent"), fx.path().join("moved")).unwrap();
            std::os::unix::fs::symlink(fx.path().join("moved"), fx.path().join("parent")).unwrap();
            assert!(root.read("note.md").is_err());
        }

        #[test]
        fn binds_a_canonical_root_and_reads_a_relative_markdown_note_without_writes() {
            let fx = Fixture::new();
            let source = "# Ação\n\nSynthetic **Markdown** <script>literal</script>.\n";
            fx.write("nested/NOTE.Md", source);
            let before = fs::metadata(fx.path().join("nested/NOTE.Md")).unwrap();

            let root = Root::bind(fx.path()).expect("a real directory must bind");
            assert_eq!(root.canonical_path(), fs::canonicalize(fx.path()).unwrap());
            assert_eq!(root.read("nested/NOTE.Md").unwrap(), source);
            assert_eq!(
                fs::read(fx.path().join("nested/NOTE.Md")).unwrap(),
                source.as_bytes()
            );
            assert_eq!(
                fs::metadata(fx.path().join("nested/NOTE.Md"))
                    .unwrap()
                    .modified()
                    .unwrap(),
                before.modified().unwrap()
            );
        }
    }
}
