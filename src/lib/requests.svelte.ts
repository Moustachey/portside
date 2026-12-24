// Lets the command palette open a window that belongs to a site card
// (Snapshots, Git, Tools…). The card for `site` opens `what`, then clears it.
export type SiteWindow =
  | "logs"
  | "snapshots"
  | "database"
  | "settings"
  | "addons"
  | "tools"
  | "git"
  | "environments"
  | "share"
  | "terminal"
  | "backup"
  | "details"
  | "note";

class SiteRequests {
  current = $state<{ site: string; what: SiteWindow } | null>(null);

  open(site: string, what: SiteWindow) {
    this.current = { site, what };
  }

  take(site: string): SiteWindow | null {
    if (this.current?.site !== site) return null;
    const what = this.current.what;
    this.current = null;
    return what;
  }
}

export const siteRequests = new SiteRequests();
