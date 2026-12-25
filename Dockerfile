FROM scratch
COPY bin/zaka-rust-web /app
COPY src/panel.html /app-panel.html
COPY data /data
ENV PORT=8080 DATA_DIR=/data ADMIN_PASSWORD=cambia-esta-clave
EXPOSE 8080
ENTRYPOINT ["/app"]
