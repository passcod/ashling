# Holds what `just image-files` built. The base must be the system the server was built on, or a
# newer one: see the deploy job.
FROM ubuntu:24.04
COPY target/image/ashling-server /usr/local/bin/ashling-server
COPY target/image/editor /srv/editor
USER nobody
EXPOSE 8080
CMD ["ashling-server", "serve", "--listen", "0.0.0.0:8080", "--editor", "/srv/editor"]
