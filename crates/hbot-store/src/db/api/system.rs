use super::super::*;

impl Store {
    /// 打开（必要时创建）数据库，执行迁移并启动 db 线程。
    ///
    /// 硬前提：`journal_mode=wal`。文件系统不支持 WAL（例如某些网络盘）时返回
    /// [`StoreError::JournalMode`]，**不**静默退回 delete 模式。
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let open_total = startup_trace::Phase::start("store_open_total");

        let mut writer = open_connection(path, "role=writer")?;

        let phase = startup_trace::Phase::start("store_migrations");
        let schema_version = migrations::apply(&mut writer, now_unix_ms())?;
        phase.done();

        let mut read_connections = Vec::with_capacity(READ_CONNECTIONS);
        for index in 0..READ_CONNECTIONS {
            let role = if index == 0 {
                "role=read0"
            } else {
                "role=read1"
            };
            read_connections.push(Mutex::new(open_connection(path, role)?));
        }

        let phase = startup_trace::Phase::start("store_writer_thread");
        let (sender, receiver) = mpsc::sync_channel(WRITE_QUEUE_CAPACITY);
        let ops_thread = std::thread::Builder::new()
            .name("hbot-store-writer".to_owned())
            .spawn(move || store_loop(writer, receiver))?;
        phase.done();

        tracing::info!(
            path = %path.display(),
            schema_version,
            queue_capacity = WRITE_QUEUE_CAPACITY,
            read_connections = READ_CONNECTIONS,
            "hbot-store opened"
        );

        open_total.done();

        Ok(Self {
            ops: Mutex::new(Some(sender)),
            ops_thread: Mutex::new(Some(ops_thread)),
            reads: ReadPool::new(read_connections),
        })
    }

    /// 当前 schema 版本（`PRAGMA user_version`）。
    pub fn schema_version(&self) -> Result<u32> {
        self.read(|conn| {
            let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
            Ok(u32::try_from(version).unwrap_or(u32::MAX))
        })
    }

    /// 当前 journal_mode；正常应为 `"wal"`。
    pub fn journal_mode(&self) -> Result<String> {
        self.read(|conn| Ok(conn.query_row("PRAGMA journal_mode", [], |row| row.get(0))?))
    }

    /// 只读连接上的 `busy_timeout`（毫秒），用于自检与测试。
    pub fn busy_timeout_ms(&self) -> Result<u32> {
        self.read(|conn| {
            let timeout: i64 = conn.query_row("PRAGMA busy_timeout", [], |row| row.get(0))?;
            Ok(u32::try_from(timeout).unwrap_or(0))
        })
    }
}
