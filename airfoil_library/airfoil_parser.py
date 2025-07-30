import os

def get_precision(s_val):
    """Helper to find number of decimal places in a string."""
    if '.' in s_val:
        # Handle scientific notation like 1.23e-05 by ignoring the exponent part
        s_val = s_val.lower().split('e')[0]
        if '.' in s_val:
            return len(s_val.split('.')[1])
    return 0

def normalize_coords(coords):
    """
    Checks if coords are scaled 0-100 and normalizes them to 0-1.
    Also filters out single-point anomalies in 0-1 scaled data.
    """
    if not coords:
        return coords

    large_coord_threshold = 2.0 # Values above this are considered "large"
    large_point_count = 0
    for x, y in coords:
        if abs(x) > large_coord_threshold or abs(y) > large_coord_threshold:
            large_point_count += 1

    # If a significant portion of points are "large", assume 0-100 scaling.
    if large_point_count > len(coords) / 2:
        return [(x / 100.0, y / 100.0) for x, y in coords]
    # Otherwise, assume 0-1 scaling and filter out the few anomalous large points.
    elif large_point_count > 0:
        return [(x, y) for x, y in coords if abs(x) <= large_coord_threshold and abs(y) <= large_coord_threshold]

    # If no large points, return original coordinates
    return coords

def parse_airfoil_data(filepath):
    """
    Parses an airfoil data file, automatically detecting the format.
    Handles Selig and Lednicer formats, comments, and 0-100 scaling.
    Returns the airfoil name from filename, name from content, coordinates, and max precision.
    """
    lines = []
    with open(filepath, 'r', encoding='utf-8', errors='ignore') as f:
        for line in f:
            # Remove comments and strip whitespace
            line_content = line.split('#', 1)[0].strip()
            if line_content:
                lines.append(line_content)

    if not lines:
        return None, None, None, 0

    filename_name = os.path.splitext(os.path.basename(filepath))[0]
    content_name = filename_name # Default to filename if no name is in the file
    max_precision = 0

    # --- Format Detection: Try Lednicer first (more specific format) ---
    # Search for the Lednicer header (two numbers) in the first few lines.
    header_line_index = -1
    n_upper, n_lower = 0, 0
    for i, line in enumerate(lines[:5]): # Check first 5 lines
        try:
            parts = line.split()
            if len(parts) == 2:
                n_upper_cand = int(float(parts[0]))
                n_lower_cand = int(float(parts[1]))
                # Sanity check: do the point counts match the file length?
                if len(lines) - (i + 1) >= n_upper_cand + n_lower_cand > 0:
                    n_upper, n_lower = n_upper_cand, n_lower_cand
                    header_line_index = i
                    # If there's a line before the header, it's likely the name
                    if i > 0:
                        try:
                            # Check if the previous line is NOT coordinates
                            prev_line_parts = lines[i-1].split()
                            if len(prev_line_parts) < 2 or not all(c.isdigit() or c in '.-+eE' for c in prev_line_parts[0]):
                                content_name = lines[i-1].strip()
                        except (ValueError, IndexError):
                             content_name = lines[i-1].strip()
                    break
        except (ValueError, IndexError):
            continue

    if header_line_index != -1:
        # Found a Lednicer-style header, process as Lednicer
        start_index = header_line_index + 1
        upper_lines = lines[start_index : start_index + n_upper]
        lower_lines = lines[start_index + n_upper : start_index + n_upper + n_lower]

        upper_coords = []
        for line in upper_lines:
            line_parts = line.split()[:2]
            upper_coords.append(tuple(map(float, line_parts)))
            max_precision = max(max_precision, get_precision(line_parts[0]), get_precision(line_parts[1]))

        lower_coords = []
        for line in lower_lines:
            line_parts = line.split()[:2]
            lower_coords.append(tuple(map(float, line_parts)))
            max_precision = max(max_precision, get_precision(line_parts[0]), get_precision(line_parts[1]))

        if upper_coords and lower_coords:
            coords = list(reversed(upper_coords)) + lower_coords[1:]
            coords = normalize_coords(coords)
            return filename_name, content_name, coords, max_precision

    # --- Assume Selig Format if Lednicer detection fails ---
    data_lines = lines
    # Check if the first line is coordinates or a name, and adjust data_lines accordingly
    try:
        first_line_parts = lines[0].split()
        if len(first_line_parts) >= 2:
            float(first_line_parts[0])
            float(first_line_parts[1])
            # First line is coordinates, so all lines are data
            data_lines = lines
    except (ValueError, IndexError):
        # First line is a name, so data starts from the second line
        content_name = lines[0].strip()
        data_lines = lines[1:]

    coords = []
    for line in data_lines:
        try:
            parts = line.split()
            if len(parts) >= 2:
                x_str, y_str = parts[0], parts[1]
                # Clean strings by removing parentheses before float conversion
                x_str_clean = x_str.strip().strip('()')
                y_str_clean = y_str.strip().strip('()')
                
                x_val, y_val = float(x_str_clean), float(y_str_clean)

                coords.append((x_val, y_val))
                precision = max(get_precision(x_str), get_precision(y_str))
                max_precision = max(max_precision, precision)
        except (ValueError, IndexError):
            continue # Skip malformed coordinate lines
    
    if not coords:
        return None, None, None, 0

    coords = normalize_coords(coords)
    return filename_name, content_name, coords, max_precision
