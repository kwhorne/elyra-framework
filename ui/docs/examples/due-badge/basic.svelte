<script>
  import { DueBadge } from "@elyra/ui";

  const day = (n) => {
    const d = new Date();
    d.setDate(d.getDate() + n);
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  };
</script>

<p><DueBadge due={day(-3)} /> <DueBadge due={day(0)} /> <DueBadge due={day(1)} /> <DueBadge due={day(4)} /> <DueBadge due={day(30)} /></p>
