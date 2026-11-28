use super::*;
use hbot_core::MAX_FILE_READ_BYTES;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct TempRoot(PathBuf);

impl TempRoot {
    fn new() -> Self {
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("hbot-files-{}-{unique}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp root");
        Self(path)
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn write_then_read_round_trips_inside_the_root() {
    let root = TempRoot::new();
    let files = ProjectFiles::new(&root.0).expect("backend");
    let entry = files.write("notes/a.txt", "hello").expect("write");
    assert_eq!(entry.size, 5);
    let read = files
        .read("notes/a.txt", MAX_FILE_READ_BYTES, None)
        .expect("read");
    assert_eq!(read.text, "hello");
    assert!(!read.truncated);
    assert!(root.0.join("notes/a.txt").exists());
}

#[test]
fn escaping_the_root_is_refused() {
    let root = TempRoot::new();
    let files = ProjectFiles::new(&root.0).expect("backend");
    assert!(matches!(
        files.read("../secret", 16, None),
        Err(FileError::Denied { .. })
    ));
    assert!(matches!(
        files.write("a/../../x", "x"),
        Err(FileError::Denied { .. })
    ));
    // 绝对路径（`/etc/x`、`C:/x`）在槽位层的 `normalize_file_path` 就拒了，
    // 到不了这里；后端只负责"已经归一的相对路径不许借 .. 或链接逃出去"。
    assert!(!root.0.join("x").exists());
}

#[test]
fn reading_a_missing_file_is_not_found() {
    let root = TempRoot::new();
    let files = ProjectFiles::new(&root.0).expect("backend");
    assert!(matches!(
        files.read("nope.txt", 16, None),
        Err(FileError::NotFound { .. })
    ));
}

#[test]
fn listing_reports_files_and_directories_sorted() {
    let root = TempRoot::new();
    let files = ProjectFiles::new(&root.0).expect("backend");
    files.write("b.txt", "bb").expect("write b");
    files.write("a/x.txt", "x").expect("write a");
    let entries = files.list("", 10).expect("list");
    let paths: Vec<&str> = entries.iter().map(|entry| entry.path.as_str()).collect();
    assert_eq!(paths, vec!["a", "b.txt"]);
}

#[test]
fn removing_a_non_empty_directory_is_denied() {
    let root = TempRoot::new();
    let files = ProjectFiles::new(&root.0).expect("backend");
    files.write("dir/a.txt", "x").expect("write");
    assert!(matches!(
        files.remove("dir", false),
        Err(FileError::Denied { .. })
    ));
    files.remove("dir/a.txt", false).expect("remove file");
    files.remove("dir", false).expect("remove empty dir");
}

#[test]
fn a_truncated_read_says_so() {
    let root = TempRoot::new();
    let files = ProjectFiles::new(&root.0).expect("backend");
    files.write("long.txt", "0123456789").expect("write");
    let read = files.read("long.txt", 4, None).expect("read");
    assert_eq!(read.text, "0123");
    assert!(read.truncated);
    assert_eq!(read.bytes, 4);
}

#[test]
fn a_line_range_reads_exactly_those_lines() {
    let root = TempRoot::new();
    let files = ProjectFiles::new(&root.0).expect("backend");
    files
        .write("log.txt", "l1\nl2\nl3\nl4\nl5\n")
        .expect("write");
    let read = files
        .read("log.txt", MAX_FILE_READ_BYTES, Some(LineRange::new(2, 4)))
        .expect("read");
    assert_eq!(read.text, "l2\nl3\nl4\n");
    // 第 5 行还在 → truncated 说明「后面还有你没要的内容」，用户据此翻页。
    assert!(read.truncated);
}

#[test]
fn a_range_past_the_end_stops_at_eof_without_error() {
    let root = TempRoot::new();
    let files = ProjectFiles::new(&root.0).expect("backend");
    files.write("log.txt", "a\nb\n").expect("write");
    let read = files
        .read("log.txt", MAX_FILE_READ_BYTES, Some(LineRange::new(5, 9)))
        .expect("read");
    assert_eq!(read.text, "");
    assert!(!read.truncated);
}

#[test]
fn a_range_that_stops_before_the_end_says_truncated() {
    let root = TempRoot::new();
    let files = ProjectFiles::new(&root.0).expect("backend");
    files.write("log.txt", "a\nb\nc\n").expect("write");
    let read = files
        .read("log.txt", MAX_FILE_READ_BYTES, Some(LineRange::new(1, 2)))
        .expect("read");
    assert_eq!(read.text, "a\nb\n");
    assert!(read.truncated, "第 3 行还在，用户没拿到，必须说明");
}

#[test]
fn a_range_is_cut_on_byte_limit_without_splitting_a_character() {
    let root = TempRoot::new();
    let files = ProjectFiles::new(&root.0).expect("backend");
    // 每行三个汉字（9 字节 + 换行）；上限 10 字节只够第一行。
    files.write("log.txt", "一二三\n四五六\n").expect("write");
    let read = files
        .read("log.txt", 10, Some(LineRange::new(1, 2)))
        .expect("read");
    assert_eq!(read.text, "一二三\n");
    assert!(read.truncated);
}

#[test]
fn crlf_files_keep_their_carriage_returns() {
    let root = TempRoot::new();
    let files = ProjectFiles::new(&root.0).expect("backend");
    files.write("win.txt", "a\r\nb\r\n").expect("write");
    let read = files
        .read("win.txt", MAX_FILE_READ_BYTES, Some(LineRange::new(2, 2)))
        .expect("read");
    assert_eq!(read.text, "b\r\n");
}

#[test]
fn recursive_remove_takes_the_whole_tree_and_counts_the_entries() {
    let root = TempRoot::new();
    let files = ProjectFiles::new(&root.0).expect("backend");
    files.write("dir/a.txt", "a").expect("write a");
    files.write("dir/sub/b.txt", "b").expect("write b");
    files.write("keep.txt", "k").expect("write k");
    let removed = files.remove("dir", true).expect("recursive remove");
    // dir + a.txt + sub + b.txt
    assert_eq!(removed, 4);
    assert!(!root.0.join("dir").exists());
    assert!(root.0.join("keep.txt").exists());
}

#[test]
fn read_bytes_returns_raw_binary_and_flags_truncation() {
    let root = TempRoot::new();
    let files = ProjectFiles::new(&root.0).expect("backend");
    let bytes: [u8; 6] = [0x00, 0xff, 0x80, 0x89, 0x50, 0x4e];
    fs::write(root.0.join("blob.bin"), bytes).expect("write bin");
    let read = files.read_bytes("blob.bin", 1024).expect("read");
    assert_eq!(read.bytes, bytes);
    assert!(!read.truncated);
    let cut = files.read_bytes("blob.bin", 4).expect("read cut");
    assert_eq!(cut.bytes, &bytes[..4]);
    assert!(cut.truncated);
}

#[test]
fn a_line_range_write_replaces_only_those_lines() {
    let root = TempRoot::new();
    let files = ProjectFiles::new(&root.0).expect("backend");
    files.write("log.txt", "l1\nl2\nl3\nl4\n").expect("write");
    files
        .write_range("log.txt", "x2\nx3", LineRange::new(2, 3))
        .expect("write range");
    let read = files
        .read("log.txt", MAX_FILE_READ_BYTES, None)
        .expect("read");
    assert_eq!(read.text, "l1\nx2\nx3\nl4\n");
}

#[test]
fn a_line_range_write_keeps_crlf_untouched() {
    let root = TempRoot::new();
    let files = ProjectFiles::new(&root.0).expect("backend");
    files.write("win.txt", "a\r\nb\r\nc\r\n").expect("write");
    files
        .write_range("win.txt", "B", LineRange::new(2, 2))
        .expect("write range");
    let raw = fs::read(root.0.join("win.txt")).expect("read raw");
    assert_eq!(String::from_utf8(raw).unwrap(), "a\r\nB\r\nc\r\n");
}

#[test]
fn a_range_beyond_the_end_is_refused_instead_of_appending() {
    let root = TempRoot::new();
    let files = ProjectFiles::new(&root.0).expect("backend");
    files.write("log.txt", "only\n").expect("write");
    let error = files
        .write_range("log.txt", "x", LineRange::new(5, 6))
        .unwrap_err();
    assert!(error.to_string().contains("HBOT_FILE_INVALID"), "{error}");
    let read = files
        .read("log.txt", MAX_FILE_READ_BYTES, None)
        .expect("read");
    assert_eq!(read.text, "only\n");
}

#[cfg(unix)]
#[test]
fn recursive_remove_refuses_to_follow_a_symlink() {
    use std::os::unix::fs::symlink;

    let root = TempRoot::new();
    let files = ProjectFiles::new(&root.0).expect("backend");
    let outside = TempRoot::new();
    fs::write(outside.0.join("secret.txt"), "s").expect("write secret");
    fs::create_dir_all(root.0.join("dir")).expect("mkdir");
    symlink(&outside.0, root.0.join("dir/link")).expect("symlink");
    assert!(matches!(
        files.remove("dir", true),
        Err(FileError::Denied { .. })
    ));
    // 拒绝发生在删除之前：树与链接目标都还在。
    assert!(root.0.join("dir/link").exists());
    assert!(outside.0.join("secret.txt").exists());
}

// ---- 磁盘配额（`limits.quotaMb`） ----------------------------------------

/// 带账本的后端：`bot_file_usage` 有外键，所以库里必须先有项目行与 bot 行。
struct QuotaFixture {
    root: TempRoot,
    store: Arc<Store>,
    project_id: hbot_store::ProjectId,
    bot_id: BotId,
}

impl QuotaFixture {
    fn new() -> Self {
        let root = TempRoot::new();
        let store = Arc::new(Store::open(root.0.join("hbot.db")).expect("open store"));
        let project_id = hbot_store::ProjectId::from_uuid(uuid::Uuid::from_u128(0x9abc));
        let bot_id = BotId::from_uuid(uuid::Uuid::from_u128(0x9abd));
        store
            .insert_project(&hbot_store::Project {
                id: project_id,
                name: "quota".to_owned(),
                path: root.0.to_string_lossy().into_owned(),
                created_at: 1,
            })
            .expect("insert project");
        store
            .insert_bot(&hbot_store::Bot {
                id: bot_id,
                project_id,
                name: "quota-bot".to_owned(),
                platform: "local".to_owned(),
                config_json: "{}".to_owned(),
                enabled: true,
                created_at: 2,
            })
            .expect("insert bot");
        Self {
            root,
            store,
            project_id,
            bot_id,
        }
    }

    fn backend(&self, bot_id: BotId, limit: u64) -> ProjectFiles {
        ProjectFiles::new(&self.root.0)
            .expect("backend")
            .with_quota(
                bot_id,
                Arc::clone(&self.store),
                Arc::new(hbot_adapters::SystemClock),
                limit,
            )
    }

    fn files(&self, limit: u64) -> ProjectFiles {
        self.backend(self.bot_id, limit)
    }

    fn used(&self, bot_id: BotId) -> u64 {
        self.store.file_usage(&bot_id).expect("read usage")
    }
}

#[test]
fn a_write_beyond_the_quota_is_refused_and_nothing_is_written() {
    let fixture = QuotaFixture::new();
    let files = fixture.files(10);
    files
        .write("a.txt", "0123456789")
        .expect("write fills the quota");
    assert_eq!(fixture.used(fixture.bot_id), 10);

    let error = files.write("b.txt", "x").unwrap_err();
    assert!(error.to_string().contains("HBOT_FILE_QUOTA"), "{error}");
    assert_eq!(fixture.used(fixture.bot_id), 10, "被拒的写不该记账");
    assert!(
        !fixture.root.0.join("b.txt").exists(),
        "拒绝要发生在写盘之前"
    );
}

#[test]
fn an_overwrite_that_shrinks_gives_the_difference_back() {
    let fixture = QuotaFixture::new();
    let files = fixture.files(10);
    files
        .write("a.txt", "0123456789")
        .expect("write fills the quota");
    files.write("a.txt", "ab").expect("覆盖写变短不需要新额度");
    assert_eq!(fixture.used(fixture.bot_id), 2, "改短要退账");
    files
        .write("b.txt", "01234567")
        .expect("退回来的额度可以再用");
    assert_eq!(fixture.used(fixture.bot_id), 10);
}

#[test]
fn removing_a_file_gives_its_bytes_back() {
    let fixture = QuotaFixture::new();
    let files = fixture.files(8);
    files
        .write("a.txt", "01234567")
        .expect("write fills the quota");
    assert_eq!(files.remove("a.txt", false).expect("remove"), 1);
    assert_eq!(fixture.used(fixture.bot_id), 0);
    files
        .write("a.txt", "01234567")
        .expect("删除之后额度回来了");
}

#[test]
fn removing_a_directory_gives_back_the_whole_tree() {
    let fixture = QuotaFixture::new();
    let files = fixture.files(6);
    files.write("tmp/a.txt", "aa").expect("write a");
    files.write("tmp/sub/b.txt", "bbbb").expect("write b");
    assert_eq!(fixture.used(fixture.bot_id), 6);
    // 条目数含目录本身：tmp、tmp/a.txt、tmp/sub、tmp/sub/b.txt。
    assert_eq!(files.remove("tmp", true).expect("remove tree"), 4);
    assert_eq!(
        fixture.used(fixture.bot_id),
        0,
        "目录按整棵树的文件字节退账"
    );
}

#[test]
fn a_failed_line_range_write_does_not_eat_the_quota() {
    let fixture = QuotaFixture::new();
    let files = fixture.files(16);
    files.write("log.txt", "only\n").expect("write");
    assert_eq!(fixture.used(fixture.bot_id), 5);

    // 行号越界：写前已经按上界预留，失败必须原样撤销。
    let error = files
        .write_range("log.txt", "x", LineRange::new(5, 6))
        .unwrap_err();
    assert!(error.to_string().contains("HBOT_FILE_INVALID"), "{error}");
    assert_eq!(fixture.used(fixture.bot_id), 5, "失败的写不该吃掉额度");
}

#[test]
fn a_line_range_write_settles_to_the_real_file_size() {
    let fixture = QuotaFixture::new();
    let files = fixture.files(64);
    files.write("log.txt", "l1\nl2\nl3\n").expect("write");
    assert_eq!(fixture.used(fixture.bot_id), 9);

    files
        .write_range("log.txt", "X", LineRange::new(2, 2))
        .expect("write range");
    // 上界预留 9 + 1 + 2 = 12，写完的真实大小是 8（`l2` 换成了 `X`），
    // 所以既要把多留的 4 字节退回去，也要把变短的 1 字节退掉：账本落到 8。
    assert_eq!(fixture.used(fixture.bot_id), 8, "按实际大小对账");
}

#[test]
fn a_quota_of_zero_is_unlimited_but_still_ledgered() {
    let fixture = QuotaFixture::new();
    let files = fixture.files(0);
    let big = "x".repeat(4096);
    files.write("big.txt", &big).expect("0 = 不限");
    assert_eq!(fixture.used(fixture.bot_id), 4096, "不限也记账（排障要看）");
}

#[test]
fn another_bot_does_not_share_the_ledger() {
    let fixture = QuotaFixture::new();
    let other_id = BotId::from_uuid(uuid::Uuid::from_u128(0x9abe));
    fixture
        .store
        .insert_bot(&hbot_store::Bot {
            id: other_id,
            project_id: fixture.project_id,
            name: "other".to_owned(),
            platform: "local".to_owned(),
            config_json: "{}".to_owned(),
            enabled: true,
            created_at: 3,
        })
        .expect("insert other bot");

    fixture
        .files(10)
        .write("a.txt", "0123456789")
        .expect("write fills the first bot quota");
    assert_eq!(fixture.used(fixture.bot_id), 10);
    assert_eq!(fixture.used(other_id), 0, "账本按 bot 分，不能串");

    let other = fixture.backend(other_id, 4);
    other
        .write("b.txt", "abcd")
        .expect("另一只 bot 有自己的额度");
    assert_eq!(fixture.used(other_id), 4);
    assert_eq!(fixture.used(fixture.bot_id), 10);
}
