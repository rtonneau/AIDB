# Trace gaps

Scenarios that no test traces, on purpose.

- project-connection/home folder — platform — `init_refuses_the_home_folder` in tests/cli.rs checks it on Linux and macOS only: Windows gives the real home folder whatever the environment says, and a test must not run init there
