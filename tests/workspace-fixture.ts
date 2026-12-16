import type { Project, RecentProject, Report, Workspace, WorkspaceView } from '../src/types';

// In-memory stand-in for native workspace persistence. No provider/repository access.
export function workspaceFixture(projects: Project[], reports: Report[]) {
  let currentId: string | null = null;
  const recent: RecentProject[] = projects.map(({ id, name, path }) => ({ id, name, path, selectedAnalysisId: null, view: 'new_analysis' }));
  const missing = new Set<string>();
  const snapshot = (): Workspace => {
    const currentProject = recent.find(item => item.id === currentId) ?? null;
    return structuredClone({ currentProject, recentProjects: recent,
      project: !missing.has(currentId ?? '') ? projects.find(item => item.id === currentId) ?? null : null,
      reports: reports.filter(item => item.projectId === currentId),
      repositoryError: missing.has(currentId ?? '') ? 'Choose a local repository containing commits.' : null });
  };
  const selectProject = async (id: string) => {
    const index = recent.findIndex(item => item.id === id);
    if (index < 0) throw Error('Unknown fixture project');
    recent.unshift(...recent.splice(index, 1)); currentId = id;
    return snapshot();
  };
  const selectAnalysis = async (id: string, analysisId: string | null, view: WorkspaceView) => {
    if (id !== currentId || (analysisId && !reports.some(item => item.id === analysisId && item.projectId === id))) throw Error('Invalid fixture analysis scope');
    const item = recent.find(item => item.id === id)!;
    item.selectedAnalysisId = analysisId; item.view = view;
  };
  return { snapshot, selectProject, selectAnalysis, chooseProject: () => selectProject(projects[0].id), missing, reports };
}
