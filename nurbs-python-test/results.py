import os
import re
import matplotlib.pyplot as plt
import pandas as pd
import numpy as np

def list_folders(directory_path="./AG34/"):
    """
    Lists all folder names in the specified directory.
    
    Args:
        directory_path (str): Path to the directory to scan
        
    Returns:
        list: List of folder names
    """
    try:
        # Check if the directory exists
        if not os.path.exists(directory_path):
            print(f"Error: Directory '{directory_path}' does not exist")
            return []
            
        # Get all folders in the directory
        folders = [f for f in os.listdir(directory_path) 
                  if os.path.isdir(os.path.join(directory_path, f))]
        
        # Print the folders
        if folders:
            print(f"Folders in {directory_path}:")
            for folder in folders:
                print(f"- {folder}")
        else:
            print(f"No folders found in {directory_path}")
            
        return folders
        
    except Exception as e:
        print(f"Error reading directory: {e}")
        return []

def process_curve_data_files(directory_path="./AG34/"):
    """
    Processes curve data files in each folder of the specified directory.
    
    Args:
        directory_path (str): Path to the parent directory
        
    Returns:
        dict: Dictionary with folder names as keys and lists of curve data as values
    """
    results = {}
    folders = list_folders(directory_path)
    
    for folder in folders:
        folder_path = os.path.join(directory_path, folder)
        curve_files = []
        
        # Find all curve_data files in the folder
        for file in os.listdir(folder_path):
            if file.startswith("curve_data") and file.endswith(".txt"):
                curve_files.append(file)
        
        if curve_files:
            results[folder] = []
            print(f"\nProcessing {len(curve_files)} curve data files in '{folder}':")
            
            for curve_file in curve_files:
                file_path = os.path.join(folder_path, curve_file)
                try:
                    # Extract control points number from filename
                    control_points_match = re.search(r'curve_data_(\d+)\.txt', curve_file)
                    control_points_from_name = int(control_points_match.group(1)) if control_points_match else None
                    
                    with open(file_path, 'r') as f:
                        content = f.read()
                        
                    # Parse key information
                    cp_count_match = re.search(r'Number of control points: (\d+)', content)
                    degree_match = re.search(r'Degree: (\d+)', content)
                    error_match = re.search(r'Error: ([\d\.e\-]+)', content)
                    duration_match = re.search(r'Duration: ([\d\.e\-]+) seconds', content)
                    
                    curve_info = {
                        'filename': curve_file,
                        'control_points': int(cp_count_match.group(1)) if cp_count_match else None,
                        'degree': int(degree_match.group(1)) if degree_match else None,
                        'error': float(error_match.group(1)) if error_match else None,
                        'duration': float(duration_match.group(1)) if duration_match else None
                    }
                    
                    results[folder].append(curve_info)
                    print(f"  - {curve_file}: {curve_info['control_points']} control points, degree {curve_info['degree']}, error {curve_info['error']}, duration {curve_info['duration']} seconds")
                    
                except Exception as e:
                    print(f"  - Error processing {curve_file}: {e}")
        
        else:
            print(f"\nNo curve data files found in '{folder}'")
    
    return results

def save_results_to_tsv(results, output_dir="./results/"):
    """
    Saves the curve data results to tab-separated value files, one per folder.
    Data is sorted by control points size and uses comma as decimal separator.
    
    Args:
        results (dict): Dictionary with folder names as keys and lists of curve data as values
        output_dir (str): Directory to save the TSV files
    """
    # Create output directory if it doesn't exist
    os.makedirs(output_dir, exist_ok=True)
    
    print(f"\nSaving results to TSV files in {output_dir}:")
    
    for folder, curve_data_list in results.items():
        if not curve_data_list:
            print(f"  - No data to save for folder '{folder}'")
            continue
            
        # Create a valid filename from the folder name
        safe_folder_name = folder.replace(' ', '_').replace('/', '_').replace('\\', '_')
        output_file = os.path.join(output_dir, f"{safe_folder_name}_results.tsv")
        
        try:
            # Sort curve data list by control points size
            sorted_data = sorted(curve_data_list, key=lambda x: x.get('control_points', 0))
            
            with open(output_file, 'w') as f:
                # Write header
                f.write("ctrlpts_size\terror\tduration\n")
                
                # Write data rows in sorted order
                for curve_info in sorted_data:
                    ctrl_pts = curve_info.get('control_points', '')
                    error = str(curve_info.get('error', '')).replace('.', ',')
                    duration = str(curve_info.get('duration', '')).replace('.', ',')
                    
                    f.write(f"{ctrl_pts}\t{error}\t{duration}\n")
                    
            print(f"  - Saved data for '{folder}' to {output_file}")
            
        except Exception as e:
            print(f"  - Error saving data for '{folder}': {e}")
    
    print("\nSaving complete.")

def plot_results(results_dir="./results/"):
    """
    Reads TSV files from results directory and creates a single plot with log scale
    showing error vs control points for all datasets.
    
    Args:
        results_dir (str): Directory containing the TSV result files
    """
    # Check if the directory exists
    if not os.path.exists(results_dir):
        print(f"Error: Results directory '{results_dir}' does not exist")
        return
    
    # Get all TSV files in the directory
    tsv_files = [f for f in os.listdir(results_dir) if f.endswith("_results.tsv")]
    
    if not tsv_files:
        print(f"No TSV files found in '{results_dir}'")
        return
    
    print(f"\nCreating combined plot for {len(tsv_files)} result files:")
    
    # Create plots directory if it doesn't exist
    plots_dir = os.path.join(results_dir, "plots")
    os.makedirs(plots_dir, exist_ok=True)
    
    # Create a single figure for all datasets
    plt.figure(figsize=(12, 8))
    
    # Track successful plots for legend
    legend_entries = []
    
    for i, tsv_file in enumerate(tsv_files):
        file_path = os.path.join(results_dir, tsv_file)
        try:
            # Get folder name from file name
            folder_name = tsv_file.replace("_results.tsv", "")
            
            # Read the TSV file - need to handle comma as decimal separator
            df = pd.read_csv(file_path, sep='\t', decimal=',')
            
            # Set line width thicker for geomdl dataset, and add transparency to all
            linewidth = 3.0 if 'geomdl' in folder_name.lower() else 1.5
            
            plt.plot(
                df['ctrlpts_size'], 
                df['error'], 
                linestyle='-',
                label=folder_name,
                linewidth=linewidth,
                alpha=0.7  # Add translucency to all lines
            )
            
            legend_entries.append(folder_name)
            print(f"  - Added '{folder_name}' to combined plot {'(with thicker line)' if 'geomdl' in folder_name.lower() else ''}")
            
        except Exception as e:
            print(f"  - Error adding {tsv_file} to plot: {e}")
    
    # Configure the plot
    plt.yscale('log')
    plt.xlabel('Control Points Size')
    plt.ylabel('Error (log scale)')
    plt.title('Error vs Control Points Size for All Datasets')
    plt.grid(True, which="both", ls="--")
    plt.legend()
    
    # Save the combined plot
    plot_path = os.path.join(plots_dir, "combined_error_plot.png")
    plt.savefig(plot_path)
    plt.close()
    
    print(f"\nCombined plot saved to {plot_path}")
    print("\nPlotting complete.")

def plot_relative_results(results_dir="./results/"):
    """
    Creates a plot showing error relative to GEOMDL as a baseline (constant value at 1.0).
    Values below 1.0 mean better than GEOMDL, values above 1.0 mean worse than GEOMDL.
    
    Args:
        results_dir (str): Directory containing the TSV result files
    """
    # Check if the directory exists
    if not os.path.exists(results_dir):
        print(f"Error: Results directory '{results_dir}' does not exist")
        return
    
    # Get all TSV files in the directory
    tsv_files = [f for f in os.listdir(results_dir) if f.endswith("_results.tsv")]
    
    if not tsv_files:
        print(f"No TSV files found in '{results_dir}'")
        return
    
    print(f"\nCreating relative error plot with GEOMDL as baseline:")
    
    # Create plots directory if it doesn't exist
    plots_dir = os.path.join(results_dir, "plots")
    os.makedirs(plots_dir, exist_ok=True)
    
    # Find the GEOMDL file
    geomdl_file = None
    datasets = {}
    
    # First read all datasets
    for tsv_file in tsv_files:
        file_path = os.path.join(results_dir, tsv_file)
        folder_name = tsv_file.replace("_results.tsv", "")
        
        try:
            # Read the TSV file
            df = pd.read_csv(file_path, sep='\t', decimal=',')
            datasets[folder_name] = df
            
            # Check if this is the GEOMDL dataset
            if 'geomdl' in folder_name.lower():
                geomdl_file = folder_name
                print(f"  - Found GEOMDL dataset: '{folder_name}'")
        except Exception as e:
            print(f"  - Error reading {tsv_file}: {e}")
    
    if not geomdl_file:
        print("  - No GEOMDL dataset found. Cannot create relative error plot.")
        return
    
    # Get GEOMDL data
    geomdl_df = datasets[geomdl_file]
    
    # Create figure
    plt.figure(figsize=(12, 8))
    
    # Draw horizontal line at y=1.0 representing GEOMDL baseline
    plt.axhline(y=1.0, color='black', linestyle='-', linewidth=2.0, label="GEOMDL (baseline)", alpha=0.7)
    
    # Process each dataset
    for name, df in datasets.items():
        # Skip GEOMDL itself as it's the baseline
        if name == geomdl_file:
            continue
            
        try:
            # Find common control point sizes between this dataset and GEOMDL
            relative_data = []
            x_values = []
            
            for ctrl_pts in df['ctrlpts_size'].values:
                # Find matching control points size in GEOMDL data
                geomdl_match = geomdl_df[geomdl_df['ctrlpts_size'] == ctrl_pts]
                
                if not geomdl_match.empty:
                    # Calculate relative error (dataset error / geomdl error)
                    dataset_error = df[df['ctrlpts_size'] == ctrl_pts]['error'].values[0]
                    geomdl_error = geomdl_match['error'].values[0]
                    relative_error = dataset_error / geomdl_error
                    
                    relative_data.append(relative_error)
                    x_values.append(ctrl_pts)
            
            # Plot relative error
            if x_values:
                linewidth = 1.5
                plt.plot(
                    x_values,
                    relative_data,
                    linestyle='-',
                    label=name,
                    linewidth=linewidth,
                    alpha=0.7
                )
                print(f"  - Added '{name}' to relative error plot")
        except Exception as e:
            print(f"  - Error adding {name} to relative plot: {e}")
    
    # Configure the plot
    plt.yscale('log')
    plt.xlabel('Control Points Size')
    plt.ylabel('Relative Error (GEOMDL = 1.0)')
    plt.title('Error Relative to GEOMDL Baseline')
    plt.grid(True, which="both", ls="--")
    plt.legend()
    
    # Save the plot
    plot_path = os.path.join(plots_dir, "relative_error_plot.png")
    plt.savefig(plot_path)
    plt.close()
    
    print(f"\nRelative error plot saved to {plot_path}")

def plot_relative_results_uniform(results_dir="./results/"):
    """
    Creates a plot showing error relative to uniform as a baseline (constant value at 1.0).
    Values below 1.0 mean better than uniform, values above 1.0 mean worse than uniform.
    
    Args:
        results_dir (str): Directory containing the TSV result files
    """
    # Check if the directory exists
    if not os.path.exists(results_dir):
        print(f"Error: Results directory '{results_dir}' does not exist")
        return
    
    # Get all TSV files in the directory
    tsv_files = [f for f in os.listdir(results_dir) if f.endswith("_results.tsv")]
    
    if not tsv_files:
        print(f"No TSV files found in '{results_dir}'")
        return
    
    print(f"\nCreating relative error plot with uniform as baseline:")
    
    # Create plots directory if it doesn't exist
    plots_dir = os.path.join(results_dir, "plots")
    os.makedirs(plots_dir, exist_ok=True)
    
    # Find the uniform file
    uniform_file = None
    datasets = {}
    
    # First read all datasets
    for tsv_file in tsv_files:
        file_path = os.path.join(results_dir, tsv_file)
        folder_name = tsv_file.replace("_results.tsv", "")
        
        try:
            # Read the TSV file
            df = pd.read_csv(file_path, sep='\t', decimal=',')
            datasets[folder_name] = df
            
            # Check if this is the uniform dataset
            if 'uniform' in folder_name.lower():
                uniform_file = folder_name
                print(f"  - Found uniform dataset: '{folder_name}'")
        except Exception as e:
            print(f"  - Error reading {tsv_file}: {e}")
    
    if not uniform_file:
        print("  - No uniform dataset found. Cannot create relative error plot.")
        return
    
    # Get uniform data
    uniform_df = datasets[uniform_file]
    
    # Create figure
    plt.figure(figsize=(12, 8))
    
    # Draw horizontal line at y=1.0 representing uniform baseline
    plt.axhline(y=1.0, color='black', linestyle='-', linewidth=2.0, label="uniform (baseline)", alpha=0.7)
    
    # Process each dataset
    for name, df in datasets.items():
        # Skip uniform itself as it's the baseline
        if name == uniform_file:
            continue
            
        try:
            # Find common control point sizes between this dataset and uniform
            relative_data = []
            x_values = []
            
            for ctrl_pts in df['ctrlpts_size'].values:
                # Find matching control points size in uniform data
                uniform_match = uniform_df[uniform_df['ctrlpts_size'] == ctrl_pts]
                
                if not uniform_match.empty:
                    # Calculate relative error (dataset error / uniform error)
                    dataset_error = df[df['ctrlpts_size'] == ctrl_pts]['error'].values[0]
                    uniform_error = uniform_match['error'].values[0]
                    relative_error = dataset_error / uniform_error
                    
                    relative_data.append(relative_error)
                    x_values.append(ctrl_pts)
            
            # Plot relative error
            if x_values:
                linewidth = 1.5
                plt.plot(
                    x_values,
                    relative_data,
                    linestyle='-',
                    label=name,
                    linewidth=linewidth,
                    alpha=0.7
                )
                print(f"  - Added '{name}' to relative error plot")
        except Exception as e:
            print(f"  - Error adding {name} to relative plot: {e}")
    
    # Configure the plot
    plt.yscale('log')
    plt.xlabel('Control Points Size')
    plt.ylabel('Relative Error (uniform = 1.0)')
    plt.title('Error Relative to uniform Baseline')
    plt.grid(True, which="both", ls="--")
    plt.legend()
    
    # Save the plot
    plot_path = os.path.join(plots_dir, "relative_to_uniform_error_plot.png")
    plt.savefig(plot_path)
    plt.close()
    
    print(f"\nRelative error plot saved to {plot_path}")


import time

# Execute the function if running as the main script
if __name__ == "__main__":
    while True:
        path = "./AG34"
        results = process_curve_data_files(path)
        save_results_to_tsv(results, output_dir=f"{path}/results/")
        plot_results(results_dir=f"{path}/results/")
        plot_relative_results(results_dir=f"{path}/results/")
        plot_relative_results_uniform(results_dir=f"{path}/results/")
        time.sleep(60)