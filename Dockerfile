FROM alpine:latest
COPY bin/zaka-rust-web /app
COPY src/panel.html /app-panel.html
COPY data /data
ENV PORT=8080 DATA_DIR=/data ADMIN_PASSWORD=tyrone.HN
EXPOSE 8080
RUN chmod +x bin/zaka-rust-web
RUN chmod +x /app
ENTRYPOINT ["/app"]
