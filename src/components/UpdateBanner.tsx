import type { UpdateCheckResult } from "../hooks/useUpdateCheck";

type UpdateBannerProps = {
  updateInfo: UpdateCheckResult;
  onDismissUpdate: (version: string) => void;
  onOpenRelease: (url: string) => void;
};

/** Says a newer release is out. The update itself comes from where emobie was installed. */
export function UpdateBanner({
  updateInfo,
  onDismissUpdate,
  onOpenRelease,
}: UpdateBannerProps) {
  if (!updateInfo.newerAvailable) return null;

  return (
    <div className="settings-update-banner">
      <p className="settings-hint">
        {updateInfo.detail} (you have v{updateInfo.current})
      </p>
      <div className="settings-actions">
        {updateInfo.releaseUrl ? (
          <button
            type="button"
            className="btn primary"
            onClick={() => onOpenRelease(updateInfo.releaseUrl!)}
          >
            Open release
          </button>
        ) : null}
        {updateInfo.latest ? (
          <button
            type="button"
            className="btn"
            onClick={() => onDismissUpdate(updateInfo.latest!)}
          >
            Dismiss
          </button>
        ) : null}
      </div>
    </div>
  );
}
