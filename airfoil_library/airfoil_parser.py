import os

def parse_airfoil_data(filepath):
    """
    Parses an airfoil data file, automatically detecting the format.
    Handles Selig and Lednicer formats.
    Returns the airfoil name (derived from filename) and a list of (x, y) coordinates.
    """
    with open(filepath, 'r', encoding='utf-8', errors='ignore') as f:
        lines = [line.strip() for line in f.readlines() if line.strip()]

    if not lines:
        return None, None

    name = os.path.splitext(os.path.basename(filepath))[0]
    data_lines = lines

    # --- Format Detection: Try Lednicer first (more specific format) ---
    try:
        parts = lines[0].split()
        if len(parts) == 2:
            n_upper = int(float(parts[0]))
            n_lower = int(float(parts[1]))
            
            # Basic sanity check for Lednicer format
            if len(lines) - 1 >= n_upper + n_lower > 0:
                upper_lines = lines[1 : 1 + n_upper]
                lower_lines = lines[1 + n_upper : 1 + n_upper + n_lower]

                upper_coords = [tuple(map(float, line.split()[:2])) for line in upper_lines]
                lower_coords = [tuple(map(float, line.split()[:2])) for line in lower_lines]

                # Combine into a single contour (Selig style: TE -> Upper -> LE -> Lower -> TE)
                if upper_coords and lower_coords:
                    coords = list(reversed(upper_coords)) + lower_coords[1:]
                    return name, coords
    except (ValueError, IndexError):
        # Not a Lednicer file, proceed to check for Selig format
        pass

    # --- Assume Selig Format ---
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
        data_lines = lines[1:]

    coords = []
    for line in data_lines:
        try:
            parts = line.split()
            if len(parts) >= 2:
                coords.append((float(parts[0]), float(parts[1])))
        except (ValueError, IndexError):
            continue # Skip malformed coordinate lines
    
    if not coords:
        return None, None

    return name, coords
