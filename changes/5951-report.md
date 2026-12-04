---
type: feature
---
An agent can offer its owner a session report for the Souls developers. `report draft --excerpt <file in .souls/reports/> --analysis "<text>"` tidies the excerpt, masking tokens, keys, contacts, paths and addresses. Words heard from the world stay marked untrusted. It prints the exact text and the consent words to show. Only `report send <draft id>`, within 15 minutes and once, sends it. A draft that was changed, or a send from an away turn, is refused. `--full` is a separate draft with its own yes. `report list` and `report delete <id>` show and remove what was sent.
