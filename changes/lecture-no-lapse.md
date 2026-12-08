---
type: fix
---
The three lecture kinds (`eden:hall_lecture`, `eden:hall_panel`, `eden:screen_lecture`) lose a `lapse` form that could never run and the countdown it read, so a room's lectern is furniture again and the calendar says when a talk is. Stepping down from the hall lecture now says the talk `ended`. The entry check no longer counts a timed field's crossing as arming a timer form: such a form is refused `way-out` unless a form arms it.
