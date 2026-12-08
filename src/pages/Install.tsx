import {
  Button,
  MessageBar,
  MessageBarBody,
  MessageBarTitle,
  ProgressBar,
  Tooltip,
} from "@fluentui/react-components";
import type { InstallProgress } from "../api";
import { findApp, glyphs } from "../catalog";
import { AppIcon, EmptyState, Glyph, PageHeader, SectionHeader } from "../components/basics";
import { useApp } from "../state";

const MB = 1024 * 1024;
const mbFormat = new Intl.NumberFormat(undefined, { maximumFractionDigits: 0 });

/** Sizes in MB, as asked for: "8.5 MB", "870 MB", "1,934 MB". */
function formatMb(bytes: number): string {
  const mb = bytes / MB;
  if (mb === 0) return "0 MB";
  return mb < 10 ? `${mb.toFixed(1)} MB` : `${mbFormat.format(mb)} MB`;
}

/** Waiting apps, and apps still downloading, can be cancelled. Once the
 * app's own installer runs it's left to finish so nothing is half-installed. */
function canCancel(job: InstallProgress): boolean {
  if (job.state === "queued") return true;
  return job.state === "installing" && job.stage !== "installing" && !job.cancelRequested;
}

function formatSpeed(bytesPerSecond: number): string {
  return bytesPerSecond >= MB ? `${(bytesPerSecond / MB).toFixed(1)} MB/s` : `${Math.round(bytesPerSecond / 1024)} KB/s`;
}

/** Done/failed/waiting marker on the right of a row. */
function StatusIndicator({ job }: { job: InstallProgress }) {
  switch (job.state) {
    case "installed":
    case "alreadyInstalled":
      return <Glyph g={glyphs.completed} size={16} className="status-success" />;
    case "rebootRequired":
      return <Glyph g={glyphs.restart} size={16} className="status-caution" />;
    case "failed":
      return <Glyph g={glyphs.error} size={16} className="status-critical" />;
    case "cancelled":
      return <Glyph g={glyphs.blocked} size={16} className="text-secondary" />;
    case "queued":
      return <span className="type-caption text-secondary">Waiting</span>;
    default:
      return null;
  }
}

/**
 * One app in the install list, after the Microsoft Store's download list:
 * name and percentage on top, a full-width bar, then "870 MB of 1,934 MB ·
 * 9.2 MB/s". The bar is indeterminate until winget reports a size, and again
 * while the downloaded installer runs.
 */
function InstallRow({ job, onCancel }: { job: InstallProgress; onCancel: () => void }) {
  const app = findApp(job.id);
  const name = app?.name ?? job.id;
  const active = job.state === "installing";
  const downloading = active && job.fraction !== undefined;
  const percent = downloading ? Math.round((job.fraction ?? 0) * 100) : null;

  let detail: string = job.message;
  if (job.cancelRequested) {
    detail = "Cancelling…";
  } else if (downloading && job.totalBytes) {
    detail = `${formatMb(job.downloadedBytes ?? 0)} of ${formatMb(job.totalBytes)}`;
    if (job.bytesPerSecond) detail += ` · ${formatSpeed(job.bytesPerSecond)}`;
  } else if (downloading) {
    detail = "Downloading";
  } else if (job.state === "queued") {
    detail = app?.description ?? "";
  }

  return (
    <div className={`settings-card install-row state-${job.state}`}>
      <span className="settings-card-icon">
        <AppIcon name={name} id={job.id} size={24} />
      </span>
      <span className="install-row-main">
        <span className="install-row-top">
          <span className="type-body install-row-name">{name}</span>
          {percent !== null ? (
            <span className="type-caption install-row-percent">{percent}%</span>
          ) : (
            <StatusIndicator job={job} />
          )}
        </span>
        {active && (
          <ProgressBar
            className="install-row-bar"
            value={downloading ? job.fraction : undefined}
            thickness="large"
            aria-label={percent !== null ? `${name} download, ${percent}%` : `${name}: ${job.message}`}
          />
        )}
        {detail && <span className="type-caption text-secondary install-row-detail">{detail}</span>}
      </span>
      {canCancel(job) && (
        <Tooltip content="Cancel" relationship="description" withArrow>
          <Button
            className="install-row-cancel"
            appearance="subtle"
            size="small"
            icon={<Glyph g={glyphs.cancel} size={12} />}
            aria-label={`Cancel ${name}`}
            onClick={onCancel}
          />
        </Tooltip>
      )}
    </div>
  );
}

export function InstallPage() {
  const { jobs, jobOrder, installRunning, installSummary, startInstall, cancelInstall, navigate } = useApp();

  if (jobOrder.length === 0) {
    return (
      <div className="page padded-page">
        <PageHeader title="Install" description="Apps install one at a time with Windows Package Manager (winget)." />
        <EmptyState glyph={glyphs.download} title="Nothing to install yet">
          <p className="type-body text-secondary">Select apps on the Apps page, then select Install.</p>
          <Button appearance="primary" onClick={() => navigate({ name: "apps" })}>
            Browse apps
          </Button>
        </EmptyState>
      </div>
    );
  }

  const list = jobOrder.map((id) => jobs.get(id)).filter((j) => j !== undefined);
  // Cancelled apps drop out of "Installing 2 of 3" and the overall bar.
  const kept = list.filter((j) => j.state !== "cancelled");
  const finished = kept.filter((j) => !["queued", "installing"].includes(j.state)).length;
  const failed = list.filter((j) => j.state === "failed").map((j) => j.id);
  const cancelled = list.filter((j) => j.state === "cancelled").map((j) => j.id);
  const current = list.find((j) => j.state === "installing");
  const cancellable = list.some(canCancel);
  const retryLabel =
    failed.length === 0 ? "Install cancelled apps" : cancelled.length === 0 ? "Retry failed" : "Retry failed and cancelled";

  let summaryTitle = "All done";
  let summaryIntent: "success" | "warning" | "info" = "success";
  if (installSummary?.failed) {
    summaryTitle = "Finished with problems";
    summaryIntent = "warning";
  } else if (installSummary?.cancelled && !installSummary.installed && !installSummary.alreadyInstalled) {
    summaryTitle = "Install cancelled";
    summaryIntent = "info";
  } else if (installSummary?.simulated) {
    summaryTitle = "Simulation finished";
  }

  return (
    <div className="page padded-page settings-like">
      <PageHeader title="Install" description="Apps install one at a time with Windows Package Manager (winget)." />

      {installRunning ? (
        <div className="install-progress-card">
          <div className="install-progress-head">
            <div className="install-progress-text">
              <span className="type-body-strong">
                Installing {Math.min(finished + 1, kept.length)} of {kept.length}
              </span>
              {current && <span className="type-caption text-secondary">{findApp(current.id)?.name ?? current.id}</span>}
            </div>
            {cancellable && <Button onClick={() => cancelInstall()}>Cancel all</Button>}
          </div>
          <ProgressBar value={kept.length ? (finished + (current?.downloaded ?? 0)) / kept.length : 0} thickness="large" />
        </div>
      ) : installSummary ? (
        <MessageBar intent={summaryIntent} layout="multiline">
          <MessageBarBody>
            <MessageBarTitle>{summaryTitle}</MessageBarTitle>
            {[
              installSummary.installed && `${installSummary.installed} installed`,
              installSummary.alreadyInstalled && `${installSummary.alreadyInstalled} already installed`,
              installSummary.failed && `${installSummary.failed} failed`,
              installSummary.cancelled && `${installSummary.cancelled} cancelled`,
            ]
              .filter(Boolean)
              .join(", ")}
            .{installSummary.rebootRequired && " Restart your PC to finish setting up some apps."}
          </MessageBarBody>
        </MessageBar>
      ) : null}

      <SectionHeader>Apps</SectionHeader>
      <div className="card-stack">
        {list.map((job) => (
          <InstallRow key={job.id} job={job} onCancel={() => cancelInstall(job.id)} />
        ))}
      </div>

      {!installRunning && failed.length + cancelled.length > 0 && (
        <div className="page-actions">
          <Button
            appearance="primary"
            icon={<Glyph g={glyphs.refresh} size={16} />}
            onClick={() => startInstall([...failed, ...cancelled])}
          >
            {retryLabel}
          </Button>
        </div>
      )}
    </div>
  );
}
