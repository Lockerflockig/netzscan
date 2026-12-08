# Testumgebung für netscan – läuft auch unter Docker Desktop auf Windows.
# Enthält Rust, sudo und setcap sowie einen normalen Benutzer "tester".
# Der Quellcode wird beim Start hineingemountet (siehe compose.yaml), nicht kopiert.
FROM rust:1-slim

RUN apt-get update \
 && apt-get install -y --no-install-recommends sudo libcap2-bin bash-completion less \
 && rm -rf /var/lib/apt/lists/*

# Normaler Benutzer; sudo ohne Passwort NUR in diesem Testcontainer, damit
# "cargo xtask install" ohne Rückfrage durchläuft.
RUN useradd -m -s /bin/bash tester \
 && echo 'tester ALL=(ALL) NOPASSWD: ALL' > /etc/sudoers.d/tester \
 && chmod 0440 /etc/sudoers.d/tester

# Rust auch in Login-Shells (su - tester) verfügbar machen; Cache-Ordner gehören tester.
RUN printf 'export RUSTUP_HOME=%s CARGO_HOME=%s PATH=%s/bin:$PATH\n' "$RUSTUP_HOME" "$CARGO_HOME" "$CARGO_HOME" \
      > /etc/profile.d/rust.sh \
 && mkdir -p /usr/local/cargo/registry /home/tester/netzscan/target /home/tester/.local/state \
 && chown -R tester:tester /usr/local/cargo /home/tester

COPY entrypoint.sh /usr/local/bin/netscan-test
RUN chmod 0755 /usr/local/bin/netscan-test
ENTRYPOINT ["/usr/local/bin/netscan-test"]
CMD ["shell"]
