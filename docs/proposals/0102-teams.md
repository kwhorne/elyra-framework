# RFC 0102 — Teams: a record given to a group, and taken by one of them

**Status:** implemented (2026-12-01) · **Target:** 0.70.0 · builds on [RFC 0096](0096-assigned-to.md), [RFC 0099](0099-for-me.md) and [RFC 0101](0101-approval-in-steps.md) · see [Decisions](#decisions)

## Summary

A support case comes in for *Support*, not for Grace. An invoice over the
limit needs *Finance*'s yes, from whoever is in today. RFC 0096 gave a
record a person, RFC 0101 an approval in steps of people; both left teams
out, and the inbox (RFC 0099) has no "for my team".

This RFC adds teams:

- **A team field** (`queue_id:team` in `make:resource --generate`): the
  record belongs to a team until someone takes it.
- ***Take it*:** one of the team sets the record's person field to
  themselves, in one press; the team stays on it.
- **The inbox's *For my teams*:** records with one of the user's teams
  and no person yet, newest first.
- **A team as an approval step:** any one of its members approves or
  declines; the others see it decided.

## Motivation

- **Queues are how work arrives** in support, sales, finance and HR: to
  a group first, to a person when someone picks it up. Without it, an
  app assigns everything to a lead who hands it on.
- **"Finance approves above 10 000"** is a rule about a team, not a
  person; RFC 0101's `approvalSteps()` has to pick a person today, who
  may be away.
- **RFC 0096, 0099 and 0101 left it out on purpose,** each for this RFC.

## Current state (0.70, with RFC 0101)

- A person field holds one user; *Assigned to me* filters by it.
- An approval step is a person.
- No notion of a team in the package; an app's own (Jetstream's teams,
  spatie's roles) isn't read.

## Design

### Over Laravel

- **The teams are the app's, read through one resolver:**

  ```php
  ElyraBackend::teams(
      of: fn (User $user) => $user->teams,          // the user's teams
      members: fn (Team $team) => $team->users,     // a team's people
  );
  ```

  A team is anything with a key and a name. Without the resolver, the
  package's own `elyra_teams` and `elyra_team_user` tables (its
  migration), for an app that has none.
- **`Route::elyraTeams()`:** `GET /elyra/teams?search=` (the teams the
  `elyra.teams` gate lets the user see), as `Route::elyraPeople()`.
- **A team field** is a nullable string column, named in `$teamFields`
  beside `$assignees`; the history names the team as it names a person.
- **Take it:** `POST /{resource}/{id}/take` (`Route::elyraTeams()` with
  the models): sets the record's person field to the user when they're
  in its team and the field is empty, through the `update` policy; a
  record someone took meanwhile answers 409.
- **The inbox's `team` section:** records whose team field is one of the
  user's teams and whose person field is empty, through `view`.
- **A team in an approval's steps** (`approvalSteps()` returns a team):
  the step waits for the team; any member may approve or decline it, not
  the one who asked; the step's row says who did.

### `@elyra/ui`

- **`<Team team>`:** a team's name with its initial, as `<Person>`.
- **`<TakeIt>`:** the button, shown when the record has a team the user
  is in and no person.
- **`<Inbox>`** gains the *For my teams* section with *Take it* on each.
- **`<Approval>`** says *Waiting for Finance* for a team's step.

### rata

- **`queue_id:team`** in `make:resource --backend --generate`: the
  picker (`{p}_teams(search)`), the column with `<Team>`, the filter, and
  *Take it* on the detail view when the model has a person field too.
- **`make:inbox`** reads the `team` section.

### Words

`team`, `noTeam`, `takeIt`, `taken(name)`, `forMyTeams`,
`nothingForTeams`, `waitingForTeam(name)`, and the notices' `:name took
:one :title`.

## Implementation plan

1. Laravel: the resolver and the package's own tables, `elyraTeams()`,
   `$teamFields`, *take*, the inbox's section, a team as a step; the test
   app (a *Support* team with Bob and Cy) and
   `framework/tests/laravel_teams.rs`.
2. `@elyra/ui`: `<Team>`, `<TakeIt>`, the inbox's section, `<Approval>`'s
   team step; words, docs, gallery.
3. `ratatosk`: `:team` fields, the take command, the inbox; tests and the
   smoke.
4. Docs: `backend.md`, `resources.md`, `ui/team.md`, the skills,
   CHANGELOG.

## Open questions

1. **The app's teams, or the package's?** *Recommendation:* the app's
   through the resolver, the package's tables only when there is none.
   Most apps that need teams have them already, and two lists of who's
   in finance drift apart.
2. **Is everyone in the team told of each record?** *Recommendation:*
   no. A queue of forty cases a day is forty notices to each member; the
   inbox's section and its count are where a team's work shows. The
   person who takes one is told nothing, they chose it.
3. **A person field that holds a team, or a team field beside it?**
   *Recommendation:* beside it. "Support, taken by Grace" is two facts the
   list filters by separately, and a person field stays a person.
4. **May a member take a record from another member?**
   *Recommendation:* not with *Take it*; reassigning is changing the
   person field, through the `update` policy, as today.
5. **A team's approval step: any one, or all of them?**
   *Recommendation:* any one member, not the one who asked. "All of
   finance" is RFC 0101's question 2 (several at once), which stays out.

## Decisions

Accepted 2026-12-01, with the open questions' recommendations:

1. **The app's teams,** through `ElyraBackend::teams(of:, members:)`; the
   package's own tables only for an app with none.
2. **The team isn't told of each record;** the inbox's section and its
   count show a team's work.
3. **A team field beside the person field.**
4. ***Take it* only takes what nobody has;** reassigning is changing the
   person field, through the `update` policy.
5. **A team's approval step** is decided by any one member, not the one
   who asked.

## As built

As designed, with these differences:

- **The resolver** is `ElyraBackend::teams(Team::class, of:, members:)`:
  the model as well, to find and search the teams; without one, the
  package's `Team` (`elyra_teams`, `elyra_team_user`, its migration).
- **`GET /elyra/teams?mine=1`** answers the user's own teams too.
- **Who may take it** is the policy's `take` when it has one, else its
  `update`: a queue's people often may only see the records otherwise.
- **The history's names** hold a team's next to the people's, by key; a
  person's name wins a key both share.
- **The inbox's section is `team`**, each item with its `team` (`{ id,
  name }`); `<Inbox>` shows *For my teams* only when the server answers
  it, and *Take it* through `ontake(item)`.
- **A team step's row** has `asked_of` `team:<key>` and the team's name,
  so `<Approval>` and the badge say *Waiting for Finance* as they are;
  `decided_by` (and its name) is a new column, added by
  `2026_12_06_000000_add_decided_by_to_elyra_approvals_table` for a table
  made before it. A team's step isn't told to each of it.
- **The rule for a team field** is `string|max:100`: the app's teams are
  its own table.
- **`make:resource`** writes `{p}_teams`, `{p}_team` and, with a person
  field too, `{p}_take`, which dispatches the record's update so the
  lists and the detail view follow; `make:inbox` takes through each
  model's `{p}_take`.
- **The words** are the `team` group (`team`, `noTeam`, `takeIt`,
  `taking`) and the inbox's `team`, `nothingForTeams`, `takeIt`, in
  English and Norwegian.
- **Tested** against the test app the Laravel CI job builds (the
  package's teams: Support is Bob and Cy, Finance is Cy; a customer's
  `queue_id`; over 100 000 of credit, Finance as a step):
  `framework/tests/laravel_teams.rs` is a step of its own (the teams by
  name and the user's own, the queue in the team's inboxes and not
  another's, the history naming the team, taken by one of it and not by
  someone outside it nor after someone else, Finance's step decided by
  Cy and not by Bob, `decided_by`); the upgrade migration by dropping the
  columns and migrating again; the components' tests; and
  `make:resource --backend --generate ... queue_id:team?` and `make:inbox`
  in the smoke.

## Not in this RFC

- Several people or teams on one field.
- Rules that give a record to a team (by category, by region).
- Workload across a team ("who has the fewest").

## Alternatives considered

- **Roles as teams** (spatie's roles directly): a role says what someone
  may do, not which queue they work; apps that use roles that way can
  return them from the resolver.
- **A team as a pseudo-person** (`team:12` in the person field): one
  column, but every filter, notice and name has to tell them apart.
