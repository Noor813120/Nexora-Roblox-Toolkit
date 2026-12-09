import { FileCode } from "lucide-react";
import { PlannedPage } from "../../components/layout/PlannedPage";

export function ScriptsPage() {
  return (
    <PlannedPage
      title="Script Hub"
      description="Organise and edit your script files."
      icon={FileCode}
      emptyTitle="No scripts yet"
      emptyDescription="You will be able to import, organise and edit script files. Nexora never runs scripts."
      phase="Planned for Phase 6"
    />
  );
}
