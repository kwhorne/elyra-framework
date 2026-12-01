<script>
  import { Watch } from "@elyra/ui";

  // In an app, the commands: `api.invoices_watching(id)` and `api.invoices_watch(id, on)`.
  let kept = { watching: false, count: 2 };
  const of = async () => kept;
  const onwatch = async (on) => {
    kept = { watching: on, count: kept.count + (on ? 1 : -1) };
    return kept;
  };
</script>

<Watch {of} {onwatch} />
