(() => {
    "use strict";
    const get = id => document.getElementById(id);
    const panels = ["reference", "analysis"];
    const stage = name => get(`${name}-stage`);
    const variant = name => get(`${name}-variant`);
    const render = name => {
        const template = get(`tile-${variant(name).value}-${stage(name).value}`);
        get(`${name}-view`).replaceChildren(template.content.cloneNode(true));
    };
    for (const name of panels) {
        variant(name).addEventListener("change", () => render(name));
        stage(name).addEventListener("change", () => {
            if (get("link-stages").checked) {
                stage(name === "reference" ? "analysis" : "reference").value = stage(name).value;
                panels.forEach(render);
            } else {
                render(name);
            }
        });
    }
    get("link-stages").addEventListener("change", () => {
        if (get("link-stages").checked) {
            stage("reference").value = stage("analysis").value;
            render("reference");
        }
    });
    get("view-mode").addEventListener("change", event => {
        document.body.dataset.mode = event.target.value;
    });
    get("zoom").addEventListener("input", event => {
        document.documentElement.style.setProperty("--zoom", Number(event.target.value) / 100);
        get("zoom-value").textContent = `${event.target.value}%`;
    });
    let scrolling = false;
    for (const name of panels) {
        const view = get(`${name}-view`);
        view.addEventListener("scroll", () => {
            if (!get("link-scroll").checked || scrolling) return;
            const other = get(`${name === "reference" ? "analysis" : "reference"}-view`);
            scrolling = true;
            for (const axis of ["Top", "Left"]) {
                const length = axis === "Top" ? "Height" : "Width";
                const range = view[`scroll${length}`] - view[`client${length}`];
                const otherRange = other[`scroll${length}`] - other[`client${length}`];
                other[`scroll${axis}`] = range > 0 ? view[`scroll${axis}`] / range * otherRange : 0;
            }
            scrolling = false;
        });
    }
    const data = JSON.parse(get("report-data").textContent);
    get("save-profile").addEventListener("click", () => {
        const id = get("profile-id").value.trim();
        const status = get("profile-status");
        if (!/^[A-Za-z0-9_-]+$/.test(id)) {
            status.textContent = "Use ASCII letters, numbers, '-' or '_' for the profile ID.";
            return;
        }
        if (data.existing.includes(id)) {
            status.textContent = `Profile '${id}' already exists in the loaded configuration.`;
            return;
        }
        const text = data.profiles[Number(variant("analysis").value)].split(data.marker).join(id);
        const url = URL.createObjectURL(new Blob([text], {type: "application/toml"}));
        const link = document.createElement("a");
        link.href = url;
        link.download = `${id}.toml`;
        document.body.appendChild(link);
        link.click();
        link.remove();
        setTimeout(() => URL.revokeObjectURL(url), 1000);
        status.textContent = `Download requested. Use --config ${id}.toml to load the profile.`;
    });
    panels.forEach(render);
})();
