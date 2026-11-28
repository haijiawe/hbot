use super::super::*;

impl Store {
    /// 插入项目（`projects`）。
    pub fn insert_project(&self, project: &Project) -> Result<()> {
        let project = project.clone();
        self.submit(|reply| StoreOp::InsertProject { project, reply })
    }

    /// 按 `projects.path` 查项目；不存在返回 `Ok(None)`。
    pub fn get_project_by_path(&self, path: &str) -> Result<Option<Project>> {
        let path = path.to_owned();
        self.submit(|reply| StoreOp::GetProjectByPath { path, reply })
    }
}
