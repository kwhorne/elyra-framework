<script>
  import { Person } from "@elyra/ui";
</script>

<!-- A person field's value, as the record's JSON gives it, and one with nobody. -->
<p><Person person={{ id: "9", name: "Grace Hopper" }} /></p>
<p><Person person={null} /></p>
