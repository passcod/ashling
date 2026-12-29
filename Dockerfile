# Holds what `just image-files` built. The base must be the system the server was built on, or a
# newer one: see the deploy job.
FROM ubuntu:24.04
# To check who it's talking to when it reaches its storage.
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
	&& rm -rf /var/lib/apt/lists/*
COPY target/image/ashling-server /usr/local/bin/ashling-server
COPY target/image/copilot /srv/copilot
COPY target/image/editor /srv/editor
ENV COPILOT_RUNTIME=/srv/copilot/copilot-runtime
USER nobody
EXPOSE 8080
CMD ["ashling-server", "serve", "--listen", "0.0.0.0:8080", "--editor", "/srv/editor"]
