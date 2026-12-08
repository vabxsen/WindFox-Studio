/**
 * Home header, "split welcome": app branding and the two main actions on the
 * left, the app's features as a list of navigation rows on the right.
 *
 * Built from the WinUI pieces the rest of the app uses: TitleLarge app name,
 * accent primary + standard secondary Button, an acrylic card (OverlayCornerRadius
 * 8, flyout stroke) holding SettingsCard-style rows (ControlCornerRadius 4,
 * 16px glyph column, Body/Caption text, chevron), all on the 4px grid.
 */
import { Button, Spinner } from "@fluentui/react-components";
import { useId, type ReactNode } from "react";
import { categories, glyphs } from "../catalog";
import { useApp } from "../state";
import { Glyph } from "./basics";

const APP_COUNT = categories.reduce((n, c) => n + c.apps.length, 0);

type Tone = "neutral" | "success" | "caution" | "critical";

/** One-line driver status for the Drivers row; null until a scan has run. */
function useDriverStatus(): { text: string; tone: Tone; scanning: boolean } | null {
  const { driverScan: scan, driverPhase, driverError } = useApp();
  if (driverPhase === "scanning") return { text: "Checking Windows Update…", tone: "neutral", scanning: true };
  if (driverError) return { text: "Couldn't check drivers", tone: "critical", scanning: false };
  if (!scan) return null;
  const updates = scan.updates.length;
  const problems = scan.problemDevices.length;
  if (updates > 0)
    return { text: `${updates} driver ${updates === 1 ? "update" : "updates"} available`, tone: "caution", scanning: false };
  if (problems > 0)
    return { text: `${problems} ${problems === 1 ? "device needs" : "devices need"} a driver`, tone: "caution", scanning: false };
  return { text: "Your drivers are up to date", tone: "success", scanning: false };
}

const TONE_GLYPH: Record<Tone, string> = {
  neutral: glyphs.info,
  success: glyphs.completed,
  caution: glyphs.warning,
  critical: glyphs.error,
};

function FeatureRow({
  glyph,
  title,
  description,
  onClick,
}: {
  glyph: string;
  title: string;
  description: ReactNode;
  onClick: () => void;
}) {
  return (
    <li>
      <button type="button" className="feature-row" onClick={onClick}>
        <Glyph g={glyph} size={20} className="feature-row-glyph" />
        <span className="feature-row-text">
          <span className="type-body-strong">{title}</span>
          <span className="feature-row-desc type-caption">{description}</span>
        </span>
        <Glyph g={glyphs.chevronRight} size={12} className="feature-row-chevron" />
      </button>
    </li>
  );
}

export function HomeWelcome() {
  const { navigate, scanDrivers, driverScan, driverPhase, settings } = useApp();
  const titleId = useId();
  const featuresId = useId();
  const driverStatus = useDriverStatus();
  const scanning = driverPhase === "scanning";
  const setUp = settings.interests.length > 0;

  const checkDrivers = () => {
    navigate({ name: "drivers" });
    if (!driverScan && !scanning) void scanDrivers();
  };

  return (
    <div className="home-intro-wrap">
      <div className="home-intro">
        <section className="home-brand" aria-labelledby={titleId}>
          <img src="/app-icon.svg" alt="" className="home-logo" width={72} height={72} />
          <div className="home-name">
            <h1 id={titleId} className="type-title-large">
              WindFox Studio
            </h1>
            <span className="hero-badge">v{__APP_VERSION__}</span>
          </div>
          <p className="home-tagline type-body-large">
            Pick your apps, install them together, and keep your drivers current.
          </p>
          <div className="home-actions">
            <Button appearance="primary" size="large" onClick={() => navigate({ name: "welcome" })}>
              {setUp ? "Change my picks" : "Set up this PC"}
            </Button>
            <Button size="large" onClick={checkDrivers}>
              Check drivers
            </Button>
          </div>
        </section>

        <section className="feature-card" aria-labelledby={featuresId}>
          <h2 id={featuresId} className="sr-only">
            What WindFox Studio does
          </h2>
          <ul className="feature-list">
            <FeatureRow
              glyph={glyphs.apps}
              title="Apps picked for you"
              description={`${APP_COUNT} popular apps for gaming, AI, work and more`}
              onClick={() => navigate({ name: "apps" })}
            />
            <FeatureRow
              glyph={glyphs.download}
              title="Install in one go"
              description="Official packages through winget, with one permission prompt"
              onClick={() => navigate({ name: "install" })}
            />
            <FeatureRow
              glyph={glyphs.drivers}
              title="Driver updates"
              description={
                // One persistent live region so screen readers hear scan results (WCAG 4.1.3).
                <span className="feature-status" role="status" aria-live="polite">
                  {driverStatus ? (
                    <>
                      {driverStatus.scanning ? (
                        <Spinner size="extra-tiny" />
                      ) : (
                        <Glyph g={TONE_GLYPH[driverStatus.tone]} size={12} className={`status-glyph tone-${driverStatus.tone}`} />
                      )}
                      {driverStatus.text}
                    </>
                  ) : (
                    "From Windows Update, with a restore point first"
                  )}
                </span>
              }
              onClick={() => navigate({ name: "drivers" })}
            />
            <FeatureRow
              glyph={glyphs.shield}
              title="Try it safely"
              description="Simulate mode walks through installs without changing anything"
              onClick={() => navigate({ name: "settings" })}
            />
          </ul>
        </section>
      </div>
    </div>
  );
}
