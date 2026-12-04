# Releasing

Releases carry no installers: the AUR is the only install route (`emobie`, and the prebuilt
`emobie-bin` the release workflow builds), and an AUR install is pacman's to update. The app
only says when a new version is out; it downloads and installs nothing, so there is no update
signing key to keep.
