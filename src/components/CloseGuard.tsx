/**
 * Asks before the window closes while apps or drivers are installing, since
 * closing then would quietly drop the rest of the work (WinUI ContentDialog,
 * with the safe choice as the default button).
 */
import {
  Button,
  Dialog,
  DialogActions,
  DialogBody,
  DialogContent,
  DialogSurface,
  DialogTitle,
} from "@fluentui/react-components";
import { useEffect, useRef, useState } from "react";
import { appWindow } from "../api";
import { useApp } from "../state";

type Busy = "apps" | "drivers" | "restore" | null;

const TEXT: Record<Exclude<Busy, null>, { title: string; body: string }> = {
  apps: {
    title: "Apps are still installing",
    body: "If you close WindFox Studio now, the app that's installing will finish in the background, but the apps still waiting won't be installed.",
  },
  drivers: {
    title: "Drivers are still installing",
    body: "If you close WindFox Studio now, the drivers keep installing in the background, but you won't see whether they worked or if your PC needs a restart.",
  },
  restore: {
    title: "Creating a restore point",
    body: "If you close WindFox Studio now, the restore point will still be created, but the drivers you picked won't be installed.",
  },
};

export function CloseGuard() {
  const { installRunning, driverPhase } = useApp();
  const busy: Busy = installRunning
    ? "apps"
    : driverPhase === "installing"
      ? "drivers"
      : driverPhase === "restoring"
        ? "restore"
        : null;
  const busyRef = useRef(busy);
  busyRef.current = busy;
  const [asking, setAsking] = useState<Exclude<Busy, null> | null>(null);

  useEffect(
    () =>
      appWindow.onCloseRequested((prevent) => {
        if (!busyRef.current) return;
        prevent();
        setAsking(busyRef.current);
      }),
    [],
  );

  // The work finished while the dialog was open: nothing left to warn about.
  useEffect(() => {
    if (!busy) setAsking(null);
  }, [busy]);

  const text = asking ? TEXT[asking] : null;
  return (
    <Dialog open={asking !== null} onOpenChange={(_, d) => !d.open && setAsking(null)}>
      <DialogSurface>
        <DialogBody>
          <DialogTitle>{text?.title}</DialogTitle>
          <DialogContent>{text?.body}</DialogContent>
          <DialogActions>
            <Button appearance="primary" onClick={() => setAsking(null)}>
              Keep open
            </Button>
            <Button onClick={() => void appWindow.destroy()}>Close anyway</Button>
          </DialogActions>
        </DialogBody>
      </DialogSurface>
    </Dialog>
  );
}
