import os

def get_precision(s_val):
    """Helper to find number of decimal places in a string."""
    if '.' in s_val:
        # Handle scientific notation like 1.23e-05 by ignoring the exponent part
        s_val = s_val.lower().split('e')[0]
        if '.' in s_val:
            return len(s_val.split('.')[1])
    return 0

def parse_airfoil_data(filepath):
    """
    Parses an airfoil data file, automatically detecting the format.
    Handles Selig and Lednicer formats.
    Returns the airfoil name (from filename), coordinates, and max coordinate precision.
    """
    with open(filepath, 'r', encoding='utf-8', errors='ignore') as f:
        lines = [line.strip() for line in f.readlines() if line.strip()]

    if not lines:
        return None, None, 0

    name = os.path.splitext(os.path.basename(filepath))[0]
    max_precision = 0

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

                # Combine into a single contour (Selig style: TE -> Upper -> LE -> Lower -> TE)
                if upper_coords and lower_coords:
                    coords = list(reversed(upper_coords)) + lower_coords[1:]
                    return name, coords, max_precision
    except (ValueError, IndexError):
        # Not a Lednicer file, proceed to check for Selig format
        pass

    # --- Assume Selig Format ---
    # Check if the first line is coordinates or a name, and adjust data_lines accordingly
    data_lines = lines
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
                x_str, y_str = parts[0], parts[1]
                coords.append((float(x_str), float(y_str)))
                precision = max(get_precision(x_str), get_precision(y_str))
                max_precision = max(max_precision, precision)
        except (ValueError, IndexError):
            continue # Skip malformed coordinate lines
    
    if not coords:
        return None, None, 0

    return name, coords, max_precision
