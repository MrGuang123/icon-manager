import { useImperativeHandle, useRef, useState, type Ref } from "react";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { catalogError, deleteManagedApp, isFinderApp, type AppMetadata } from "./catalog";
import { AppEditorPage, type AppEditorHandle } from "./pages/AppEditorPage";
import { AppListPage } from "./pages/AppListPage";
import type { AppEntry } from "./types/models";

type Route =
  | { name: "list" }
  | { name: "create"; draftApp?: AppMetadata }
  | { name: "edit"; entry: AppEntry };

export type IconSettingsHandle = {
  canLeave: () => boolean;
  draft: () => AppEditorHandle | null;
};

type IconSettingsProps = {
  ref?: Ref<IconSettingsHandle>;
  apps: AppEntry[];
  loading: boolean;
  loadError: string | null;
  reload: () => Promise<void>;
};

export function IconSettings({ ref, apps, loading, loadError, reload }: IconSettingsProps) {
  const [route, setRoute] = useState<Route>({ name: "list" });
  const [pendingDelete, setPendingDelete] = useState<AppEntry | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [deleteError, setDeleteError] = useState<string | null>(null);
  const editor = useRef<AppEditorHandle>(null);
  const listBusy = useRef<boolean>(null);

  useImperativeHandle(ref, () => ({
    canLeave: () => route.name === "list" ? !pendingDelete && !listBusy.current : !editor.current?.busy,
    draft: () => editor.current,
  }));

  async function confirmDelete() {
    if (!pendingDelete) return;
    setDeleting(true);
    setDeleteError(null);
    try {
      await deleteManagedApp(pendingDelete.id);
      await reload();
    } catch (error) {
      setDeleteError(catalogError(error).message);
    } finally {
      setPendingDelete(null);
      setDeleting(false);
    }
  }

  if (route.name !== "list") {
    return (
      <AppEditorPage
        key={route.name === "edit" ? route.entry.id : route.draftApp?.path ?? "create"}
        mode={route.name}
        ref={editor}
        app={route.name === "edit" ? route.entry : null}
        draftApp={route.name === "create" ? route.draftApp ?? null : null}
        onCancel={() => setRoute({ name: "list" })}
        onSaved={() => {
          setRoute({ name: "list" });
          void reload();
        }}
      />
    );
  }

  return (
    <>
      <AppListPage
        activityRef={listBusy}
        apps={apps}
        loading={loading}
        loadError={loadError ?? deleteError}
        onRetry={() => {
          setDeleteError(null);
          void reload();
        }}
        onCreate={() => setRoute({ name: "create" })}
        onCreateWithApp={(app) => setRoute({ name: "create", draftApp: app })}
        onEdit={(appId) => {
          const entry = apps.find((app) => app.id === appId);
          if (entry) setRoute({ name: "edit", entry });
        }}
        onDelete={(app) => {
          if (!app.isSelf && !isFinderApp(app)) setPendingDelete(app);
        }}
        onChanged={reload}
      />
      <ConfirmDialog
        open={pendingDelete !== null}
        title="删除管理记录？"
        description={
          <>将从列表中移除「{pendingDelete?.name}」，并删除本工具保存的图标素材。这不会恢复该应用当前的系统图标，也不能撤销。</>
        }
        confirmLabel="删除记录"
        tone="danger"
        busy={deleting}
        onConfirm={() => void confirmDelete()}
        onCancel={() => { if (!deleting) setPendingDelete(null); }}
      />
    </>
  );
}
