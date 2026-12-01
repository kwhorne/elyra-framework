<script>
  import { Approval } from "@elyra/ui";

  const ada = { id: "7", name: "Ada" };
  const grace = { id: "9", name: "Grace Hopper" };
  const now = Math.floor(Date.now() / 1000);
  // Grace's view: Ada asked her, so she may approve or decline.
  let state = {
    approval: { id: 1, state: "waiting", asked_by: ada, asked_of: grace, note: "The discount for the renewal", reason: null, at: now - 3600, decided_at: null },
    can: { ask: true, approve: true, decline: true, withdraw: false },
  };

  // In an app, the commands: `api.invoices_approval(id)`, `api.invoices_approve(id)`, …
  const of = async () => state;
  const decided = (to, reason = null) => {
    state = { approval: { ...state.approval, state: to, reason, decided_at: Math.floor(Date.now() / 1000) }, can: { ask: true, approve: false, decline: false, withdraw: false } };
    return state;
  };
  const onapprove = async () => decided("approved");
  const ondecline = async (reason) => decided("declined", reason);
  const onask = async (person, note) => {
    state = { approval: { id: 2, state: "waiting", asked_by: grace, asked_of: [ada, grace].find((p) => p.id === person) ?? ada, note, reason: null, at: Math.floor(Date.now() / 1000), decided_at: null }, can: { ask: true, approve: false, decline: false, withdraw: true } };
    return state;
  };
  const onwithdraw = async () => decided("withdrawn");
  const people = async (search) => [ada, grace].filter((p) => p.name.toLowerCase().includes(search.toLowerCase()));
</script>

<Approval {of} {onask} {onapprove} {ondecline} {onwithdraw} {people} />
