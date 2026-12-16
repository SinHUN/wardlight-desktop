use super::*;

impl Engine {
    pub(crate) fn remember_project(&self, project: &Project) -> Result<()> {
        let mut settings = self.storage.workspace()?;
        let previous = settings.projects.iter().position(|item| item.id == project.id).map(|index| settings.projects.remove(index));
        let mut recent = previous.unwrap_or(RecentProject {
            id: project.id.clone(), name: project.name.clone(), path: project.path.clone(),
            selected_analysis_id: None, view: WorkspaceView::NewAnalysis,
        });
        recent.name = project.name.clone(); recent.path = project.path.clone();
        settings.current_project_id = Some(recent.id.clone());
        settings.projects.insert(0, recent);
        settings.projects.truncate(20);
        self.storage.save_workspace(&settings)
    }

    pub fn workspace(&self) -> Result<Workspace> {
        let mut state = self.lock()?;
        let mut settings = self.storage.workspace()?;
        let mut current = settings.projects.iter().find(|item| Some(&item.id) == settings.current_project_id.as_ref()).cloned();
        let mut project = None;
        let mut repository_error = None;
        let mut reports = vec![];
        if let Some(recent) = &mut current {
            reports = self.storage.project_reports(&recent.id)?;
            if recent.selected_analysis_id.as_ref().is_some_and(|id| !reports.iter().any(|report| &report.id == id)) {
                let selected = recent.selected_analysis_id.as_ref().and_then(|id| self.storage.report(id).ok().flatten())
                    .filter(|report| report.project_id == recent.id);
                if let Some(selected) = selected {
                    // A selected older result must survive the recent-list limit.
                    reports.insert(0, selected); reports.truncate(100);
                } else {
                    recent.selected_analysis_id = None;
                    recent.view = WorkspaceView::NewAnalysis;
                    if let Some(stored) = settings.projects.iter_mut().find(|item| item.id == recent.id) { *stored = recent.clone(); }
                    self.storage.save_workspace(&settings)?;
                }
            }
            // Revalidate every restored repository through the existing read-only
            // boundary. Saved reports remain usable if that repository is gone.
            let restored = repository::canonical(PathBuf::from(&recent.path)).and_then(|path| {
                if hash(path.to_string_lossy().as_bytes()) != recent.id {
                    return Err(AppError::new("repository", "This repository has moved. Open its new location."));
                }
                repository::inspect(&path, recent.id.clone()).map(|project| (path, project))
            });
            match restored {
                Ok((path, opened)) => { state.projects.insert(recent.id.clone(), path); project = Some(opened); }
                Err(error) => { state.projects.remove(&recent.id); repository_error = Some(error.message); }
            }
        }
        Ok(Workspace { current_project: current, recent_projects: settings.projects, project, reports, repository_error })
    }

    pub fn select_project(&self, project_id: &str) -> Result<Workspace> {
        {
            let mut state = self.lock()?;
            Self::idle(&state)?;
            let mut settings = self.storage.workspace()?;
            let index = settings.projects.iter().position(|item| item.id == project_id)
                .ok_or_else(|| AppError::new("selection", "Choose a project from the recent list."))?;
            let recent = settings.projects.remove(index);
            settings.projects.insert(0, recent);
            settings.current_project_id = Some(project_id.into());
            self.storage.save_workspace(&settings)?;
            state.prepared = None;
        }
        self.workspace()
    }

    pub fn select_analysis(&self, project_id: &str, analysis_id: Option<String>, view: WorkspaceView) -> Result<()> {
        let state = self.lock()?;
        Self::idle(&state)?;
        let mut settings = self.storage.workspace()?;
        if settings.current_project_id.as_deref() != Some(project_id) {
            return Err(AppError::new("selection", "Select this project before opening its analyses."));
        }
        if let Some(id) = &analysis_id {
            if self.require_report(id)?.project_id != project_id {
                return Err(AppError::new("selection", "This analysis belongs to another project."));
            }
        } else if view != WorkspaceView::NewAnalysis {
            return Err(AppError::new("selection", "Select a saved analysis first."));
        }
        let project = settings.projects.iter_mut().find(|item| item.id == project_id)
            .ok_or_else(|| AppError::new("selection", "Choose a project from the recent list."))?;
        project.selected_analysis_id = analysis_id;
        project.view = view;
        self.storage.save_workspace(&settings)
    }
}
