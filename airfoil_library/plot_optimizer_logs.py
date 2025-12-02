"""
Plot error vs iteration/evaluation for all optimizer log files.
Reads CSV files from the optimizer_logs folder and creates comparison plots.
"""

import os
import sys
import glob
import matplotlib.pyplot as plt
import numpy as np

# Path to optimizer logs folder
SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
LOG_FOLDER = os.path.join(SCRIPT_DIR, "optimizer_logs")


def parse_log_file(filepath):
    """Parse a single optimizer log CSV file.
    
    Returns:
        dict with keys: 'iterations', 'evaluations', 'errors', 'run_name', 'optimizer', 'info'
        or None if parsing fails
    """
    iterations = []
    evaluations = []
    errors = []
    metadata = {
        'run_name': os.path.basename(filepath),
        'optimizer': 'unknown',
        'info': '',
        'total_iters': 0,
        'total_evals': 0,
        'final_error': None,
        'min_error': None,
    }
    
    try:
        with open(filepath, 'r', encoding='utf-8') as f:
            header_cols = None
            for line in f:
                line = line.strip()
                if not line:
                    continue
                
                # Parse header comments
                if line.startswith('#'):
                    if line.startswith('# Run:'):
                        metadata['run_name'] = line.split(':', 1)[1].strip()
                    elif line.startswith('# Optimizer:'):
                        metadata['optimizer'] = line.split(':', 1)[1].strip()
                    elif line.startswith('# Info:'):
                        metadata['info'] = line.split(':', 1)[1].strip()
                    elif line.startswith('# Total Iterations:'):
                        try:
                            metadata['total_iters'] = int(line.split(':', 1)[1].strip())
                        except ValueError:
                            pass
                    elif line.startswith('# Total Evaluations:'):
                        try:
                            metadata['total_evals'] = int(line.split(':', 1)[1].strip())
                        except ValueError:
                            pass
                    elif line.startswith('# Final Error:'):
                        try:
                            metadata['final_error'] = float(line.split(':', 1)[1].strip())
                        except ValueError:
                            pass
                    elif line.startswith('# Min Error:'):
                        try:
                            metadata['min_error'] = float(line.split(':', 1)[1].strip())
                        except ValueError:
                            pass
                    continue
                
                # Parse CSV header to determine format
                if line.lower().startswith('iteration'):
                    header_cols = [c.strip().lower() for c in line.split(',')]
                    continue
                
                # Parse data rows
                parts = line.split(',')
                if header_cols and len(parts) >= len(header_cols):
                    try:
                        row = {header_cols[i]: parts[i] for i in range(len(header_cols))}
                        it = int(row.get('iteration', 0))
                        # Support both old format (no evaluation column) and new format
                        ev = int(row.get('evaluation', it))  # fallback to iteration if no evaluation
                        err = float(row.get('error', 0))
                        iterations.append(it)
                        evaluations.append(ev)
                        errors.append(err)
                    except (ValueError, KeyError):
                        continue
                elif len(parts) >= 2:
                    # Fallback for files without proper header parsing
                    try:
                        it = int(parts[0])
                        if len(parts) >= 3:
                            ev = int(parts[1])
                            err = float(parts[2])
                        else:
                            ev = it
                            err = float(parts[1])
                        iterations.append(it)
                        evaluations.append(ev)
                        errors.append(err)
                    except ValueError:
                        continue
        
        if not iterations:
            return None
        
        return {
            'iterations': np.array(iterations),
            'evaluations': np.array(evaluations),
            'errors': np.array(errors),
            **metadata
        }
    except Exception as e:
        print(f"Error parsing {filepath}: {e}")
        return None


def load_all_logs(log_folder=LOG_FOLDER):
    """Load all log files from the folder."""
    pattern = os.path.join(log_folder, "*.csv")
    files = glob.glob(pattern)
    
    logs = []
    for f in sorted(files):
        data = parse_log_file(f)
        if data:
            data['filepath'] = f
            logs.append(data)
    
    return logs


# Curated list of distinct, visually appealing colors
PLOT_COLORS = [
    '#e6194b',  # red
    '#3cb44b',  # green
    '#0082c8',  # blue
    '#f58231',  # orange
    '#911eb4',  # purple
    '#46f0f0',  # cyan
    '#f032e6',  # magenta
    '#d2f53c',  # lime
    '#fabebe',  # pink
    '#008080',  # teal
    '#e6beff',  # lavender
    '#aa6e28',  # brown
    '#fffac8',  # beige
    '#800000',  # maroon
    '#aaffc3',  # mint
    '#808000',  # olive
    '#ffd8b1',  # apricot
    '#000080',  # navy
    '#808080',  # grey
    '#000000',  # black
]


def get_colors(n):
    """Get n distinct colors for plotting."""
    if n <= len(PLOT_COLORS):
        return PLOT_COLORS[:n]
    # If we need more colors, cycle through with varying alpha
    colors = []
    for i in range(n):
        colors.append(PLOT_COLORS[i % len(PLOT_COLORS)])
    return colors


def plot_all_logs(logs, log_scale=True, show_legend=True, use_evaluations=False):
    """Plot all logs on a single figure."""
    if not logs:
        print("No logs to plot.")
        return
    
    fig, ax = plt.subplots(figsize=(12, 7))
    
    colors = get_colors(len(logs))
    
    x_key = 'evaluations' if use_evaluations else 'iterations'
    x_label = 'Function Evaluations' if use_evaluations else 'Iteration'
    
    for i, log in enumerate(logs):
        label = f"{log['run_name']} ({log['optimizer']})"
        x_data = log.get(x_key, log['iterations'])
        ax.plot(x_data, log['errors'], 
                label=label, color=colors[i], alpha=0.85, linewidth=2)
    
    ax.set_xlabel(x_label, fontsize=12)
    ax.set_ylabel('Error', fontsize=12)
    ax.set_xlim(left=0, right=25000)
    title = f'Optimizer Convergence: Error vs {x_label}'
    ax.set_title(title, fontsize=14)
    
    if log_scale:
        ax.set_yscale('log')
    
    ax.grid(True, alpha=0.3)
    
    if show_legend and len(logs) <= 20:
        ax.legend(loc='upper right', fontsize=8, framealpha=0.9)
    elif len(logs) > 20:
        ax.text(0.98, 0.98, f'{len(logs)} runs', transform=ax.transAxes,
                ha='right', va='top', fontsize=10,
                bbox=dict(boxstyle='round', facecolor='white', alpha=0.8))
    
    plt.tight_layout()
    return fig, ax


def plot_by_optimizer(logs, log_scale=True, use_evaluations=False):
    """Create separate subplots for each optimizer type."""
    if not logs:
        print("No logs to plot.")
        return
    
    # Group by optimizer
    by_optimizer = {}
    for log in logs:
        opt = log['optimizer']
        if opt not in by_optimizer:
            by_optimizer[opt] = []
        by_optimizer[opt].append(log)
    
    n_opts = len(by_optimizer)
    if n_opts == 0:
        return
    
    fig, axes = plt.subplots(1, n_opts, figsize=(6 * n_opts, 6), squeeze=False)
    axes = axes[0]
    
    x_key = 'evaluations' if use_evaluations else 'iterations'
    x_label = 'Function Evaluations' if use_evaluations else 'Iteration'
    
    for idx, (opt_name, opt_logs) in enumerate(sorted(by_optimizer.items())):
        ax = axes[idx]
        colors = get_colors(len(opt_logs))
        
        for i, log in enumerate(opt_logs):
            x_data = log.get(x_key, log['iterations'])
            ax.plot(x_data, log['errors'],
                    label=log['run_name'], color=colors[i], alpha=0.85, linewidth=2)
        
        ax.set_xlabel(x_label, fontsize=11)
        ax.set_ylabel('Error', fontsize=11)
        ax.set_xlim(left=0, right=500)
        ax.set_title(f'Optimizer: {opt_name}', fontsize=12)
        
        if log_scale:
            ax.set_yscale('log')
        
        ax.grid(True, alpha=0.3)
        
        if len(opt_logs) <= 10:
            ax.legend(loc='upper right', fontsize=7, framealpha=0.9)
    
    plt.tight_layout()
    return fig, axes


def print_summary(logs):
    """Print a summary table of all logs."""
    if not logs:
        print("No logs found.")
        return
    
    print(f"\n{'='*95}")
    print(f"{'Run Name':<30} {'Optimizer':<12} {'Iters':>8} {'Evals':>8} {'Final Error':>15} {'Min Error':>15}")
    print(f"{'='*95}")
    
    for log in logs:
        name = log['run_name'][:28] if len(log['run_name']) > 28 else log['run_name']
        opt = log['optimizer'][:10] if len(log['optimizer']) > 10 else log['optimizer']
        iters = len(log['iterations'])
        evals = log['evaluations'][-1] if len(log.get('evaluations', [])) > 0 else iters
        final = log['errors'][-1] if len(log['errors']) > 0 else float('nan')
        min_err = np.min(log['errors']) if len(log['errors']) > 0 else float('nan')
        print(f"{name:<30} {opt:<12} {iters:>8} {evals:>8} {final:>15.6e} {min_err:>15.6e}")
    
    print(f"{'='*95}")
    print(f"Total: {len(logs)} log files\n")


def main():
    """Main entry point."""
    import argparse
    
    parser = argparse.ArgumentParser(description='Plot optimizer error logs')
    parser.add_argument('--folder', '-f', default=LOG_FOLDER,
                        help='Folder containing log CSV files')
    parser.add_argument('--no-log-scale', action='store_true',
                        help='Use linear scale instead of log scale for y-axis')
    parser.add_argument('--by-optimizer', '-o', action='store_true',
                        help='Create separate plots grouped by optimizer')
    parser.add_argument('--no-legend', action='store_true',
                        help='Hide legend')
    parser.add_argument('--summary', '-s', action='store_true',
                        help='Print summary table only, no plot')
    parser.add_argument('--save', type=str, default=None,
                        help='Save plot to file instead of showing')
    parser.add_argument('--iterations', '-i', action='store_true',
                        help='Plot by iterations instead of function evaluations')
    
    args = parser.parse_args()
    
    # Load logs
    print(f"Loading logs from: {args.folder}")
    logs = load_all_logs(args.folder)
    print(f"Found {len(logs)} valid log files.")
    
    if not logs:
        print("No valid log files found.")
        return
    
    # Print summary
    print_summary(logs)
    
    if args.summary:
        return
    
    # Plot
    log_scale = not args.no_log_scale
    use_evals = not args.iterations
    
    if args.by_optimizer:
        fig, _ = plot_by_optimizer(logs, log_scale=log_scale, use_evaluations=use_evals)
    else:
        fig, _ = plot_all_logs(logs, log_scale=log_scale, show_legend=not args.no_legend, use_evaluations=use_evals)
    
    if args.save:
        fig.savefig(args.save, dpi=150, bbox_inches='tight')
        print(f"Saved plot to: {args.save}")
    else:
        plt.show()


if __name__ == '__main__':
    main()
