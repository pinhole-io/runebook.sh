use super::*;

pub fn sources_from_sway(tree: &str) -> Result<Vec<RecordSource>, CaptureError> {
    let root: serde_json::Value =
        serde_json::from_str(tree).map_err(|_| CaptureError::WindowList)?;
    let mut sources = Vec::new();
    walk_sway(&root, None, &mut sources);
    Ok(sources)
}

pub(in super::super) fn focused_output(text: &str) -> Option<String> {
    let outputs: Vec<serde_json::Value> = serde_json::from_str(text).ok()?;
    let focused = outputs.iter().find(|output| json_bool(output, "focused"));
    let chosen = focused.or_else(|| outputs.first())?;
    json_str(chosen, "name").map(str::to_string)
}

#[derive(Clone)]
pub(super) struct OutputFrame {
    pub(super) name: String,
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) width: i32,
    pub(super) height: i32,
}

pub(super) fn walk_sway(
    node: &serde_json::Value,
    output: Option<OutputFrame>,
    into: &mut Vec<RecordSource>,
) {
    if into.len() == MAX_WINDOWS {
        return;
    }
    let output = if json_str(node, "type") == Some("output") {
        output_frame(node).or(output)
    } else {
        output
    };
    if let Some(source) = source_from_node(node, output.as_ref()) {
        into.push(source);
    }
    for key in ["nodes", "floating_nodes"] {
        let Some(children) = node.get(key).and_then(serde_json::Value::as_array) else {
            continue;
        };
        for child in children {
            walk_sway(child, output.clone(), into);
        }
    }
}

pub(super) fn source_from_node(
    node: &serde_json::Value,
    output: Option<&OutputFrame>,
) -> Option<RecordSource> {
    let leaf = json_array_empty(node, "nodes") && json_array_empty(node, "floating_nodes");
    let title = json_str(node, "name")?.trim().to_string();
    let hidden = node.get("visible").is_some() && !json_bool(node, "visible");
    if title.is_empty() || !leaf || hidden {
        return None;
    }
    if json_str(node, "app_id").is_none()
        && node
            .get("window")
            .and_then(serde_json::Value::as_i64)
            .is_none()
    {
        return None;
    }
    let output = output?;
    let rect = node.get("rect")?;
    let (x, y, width, height) = clip_region(output, rect)?;
    Some(RecordSource {
        title,
        target: ScreenTarget::Region {
            output: output.name.clone(),
            x,
            y,
            width,
            height,
        },
    })
}

pub(super) fn output_frame(node: &serde_json::Value) -> Option<OutputFrame> {
    let name = json_str(node, "name")?.to_string();
    if name.is_empty() {
        return None;
    }
    let rect = node.get("rect")?;
    Some(OutputFrame {
        name,
        x: json_i32(rect, "x")?,
        y: json_i32(rect, "y")?,
        width: json_i32(rect, "width")?,
        height: json_i32(rect, "height")?,
    })
}

pub(super) fn clip_region(
    output: &OutputFrame,
    window: &serde_json::Value,
) -> Option<(i32, i32, i32, i32)> {
    let x = json_i32(window, "x")?;
    let y = json_i32(window, "y")?;
    let width = json_i32(window, "width")?;
    let height = json_i32(window, "height")?;
    let x0 = x.max(output.x);
    let y0 = y.max(output.y);
    let x1 = x
        .saturating_add(width)
        .min(output.x.saturating_add(output.width));
    let y1 = y
        .saturating_add(height)
        .min(output.y.saturating_add(output.height));
    let width = x1 - x0;
    let height = y1 - y0;
    if width <= 0 || height <= 0 {
        return None;
    }
    Some((x0 - output.x, y0 - output.y, width, height))
}

pub(super) fn json_str<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(serde_json::Value::as_str)
}

pub(super) fn json_bool(value: &serde_json::Value, key: &str) -> bool {
    value
        .get(key)
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
}

pub(super) fn json_i32(value: &serde_json::Value, key: &str) -> Option<i32> {
    i32::try_from(value.get(key)?.as_i64()?).ok()
}

pub(super) fn json_array_empty(value: &serde_json::Value, key: &str) -> bool {
    value
        .get(key)
        .and_then(serde_json::Value::as_array)
        .is_none_or(Vec::is_empty)
}

pub(super) fn finish(child: &mut Child, timeout: Duration) {
    let pid = child.id().to_string();
    let _ = Command::new("kill").args(["-INT", &pid]).status();
    if wait_timeout(child, timeout).is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

pub(super) fn wait_timeout(
    child: &mut Child,
    timeout: Duration,
) -> Option<std::process::ExitStatus> {
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if start.elapsed() >= timeout => return None,
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return None,
        }
    }
}
