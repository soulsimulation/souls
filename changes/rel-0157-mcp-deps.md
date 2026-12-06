---
type: fix
---
The v2 release job installs the chat-app connector's packages (zod, through @souls/ground) before the bundle, and the v2-client CI leg downloads the pinned soul client with a token.
