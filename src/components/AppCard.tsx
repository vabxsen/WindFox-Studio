import { Tooltip } from "@fluentui/react-components";
import { glyphs, type CatalogApp } from "../catalog";
import { useApp } from "../state";
import { AppIcon, CheckMark, Glyph } from "./basics";

type Status = {
  key: "installed" | "installing" | "queued" | "failed";
  text: string;
  tone: "success" | "neutral" | "critical";
  detail?: string;
};

/**
 * 300×96 card, after WinUI Gallery's ControlItemTemplate. Install state is a
 * small badge on the logo (like WinUI's InfoBadge) plus a status line that
 * takes the description's place.
 */
export function AppCard({ app }: { app: CatalogApp }) {
  const { installed, selected, toggleSelected, jobs } = useApp();
  const isInstalled = installed?.has(app.id.toLowerCase()) ?? false;
  const job = jobs.get(app.id);
  const busy = job?.state === "queued" || job?.state === "installing";
  const isSelected = selected.includes(app.id);
  const selectable = !isInstalled && !busy;

  let status: Status | null = null;
  if (job?.state === "installing")
    status = {
      key: "installing",
      text: job.fraction !== undefined ? `Downloading ${Math.round(job.fraction * 100)}%` : job.message.startsWith("Downloading") ? "Downloading…" : "Installing…",
      tone: "neutral",
    };
  else if (job?.state === "queued") status = { key: "queued", text: "Waiting to install", tone: "neutral" };
  else if (job?.state === "failed") status = { key: "failed", text: "Install failed", tone: "critical", detail: job.message };
  else if (isInstalled) status = { key: "installed", text: "Installed", tone: "success" };

  const tooltip = status?.detail ?? app.description;

  return (
    <div
      role="checkbox"
      aria-checked={isSelected}
      aria-disabled={!selectable}
      aria-label={`${app.name}. ${status ? `${status.text}. ` : ""}${tooltip}`}
      tabIndex={selectable ? 0 : -1}
      className={`app-card ${isSelected ? "selected" : ""} ${selectable ? "selectable" : ""}`}
      onClick={() => selectable && toggleSelected(app.id)}
      onKeyDown={(e) => {
        if (selectable && (e.key === " " || e.key === "Enter")) {
          e.preventDefault();
          toggleSelected(app.id);
        }
      }}
    >
      <span className="app-card-icon">
        <AppIcon name={app.name} id={app.id} />
        {status && (
          <span className={`logo-badge badge-${status.key}`} aria-hidden>
            {status.key === "installed" && <Glyph g={glyphs.check} size={9} />}
            {status.key === "queued" && <Glyph g={""} size={9} />}
            {status.key === "failed" && <span className="logo-badge-bang">!</span>}
            {status.key === "installing" && <span className="logo-badge-ring" />}
          </span>
        )}
      </span>
      <span className="app-card-text">
        <span className="type-body-strong app-card-title">{app.name}</span>
        <Tooltip content={tooltip} relationship="description" withArrow>
          {status ? (
            <span className={`type-caption app-card-status tone-${status.tone}`}>{status.text}</span>
          ) : (
            <span className="type-caption text-secondary app-card-description">{app.description}</span>
          )}
        </Tooltip>
      </span>
      {selectable && (
        <span className="app-card-check">
          <CheckMark checked={isSelected} />
        </span>
      )}
    </div>
  );
}

export function AppGrid({ apps }: { apps: CatalogApp[] }) {
  return (
    <div className="app-grid">
      {apps.map((app) => (
        <AppCard key={app.id} app={app} />
      ))}
    </div>
  );
}
