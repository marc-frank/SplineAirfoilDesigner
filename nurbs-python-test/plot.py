from geomdl import BSpline, fitting, operations
import numpy as np
import matplotlib.pyplot as plt
from matplotlib.backends.backend_tkagg import FigureCanvasTkAgg
import tkinter as tk
from tkinter import ttk
import time
import math
import os
import re

def load_airfoil_dat(filename):
    """
    Load airfoil data from a .dat file
    
    Parameters:
        filename (str): Path to the .dat file
        
    Returns:
        list: List of [x, y] coordinates
    """
    with open(filename, 'r') as f:
        # Skip the first line (header)
        next(f)
        # Read all data points
        points = []
        for line in f:
            try:
                values = line.strip().split()
                if len(values) == 2:
                    x, y = float(values[0]), float(values[1])
                    points.append([x, y])
            except ValueError:
                continue
    return points

def get_available_optimizers(base_dir="./AG34/"):
    """Get list of available optimizer folders"""
    if not os.path.exists(base_dir):
        print(f"Error: Directory '{base_dir}' does not exist")
        return []
    
    return [f for f in os.listdir(base_dir) if os.path.isdir(os.path.join(base_dir, f))]

def get_available_control_points(optimizer, base_dir="./AG34/"):
    """Get list of available control point sizes for a given optimizer"""
    optimizer_dir = os.path.join(base_dir, optimizer)
    if not os.path.exists(optimizer_dir):
        print(f"Error: Optimizer directory '{optimizer_dir}' does not exist")
        return []
    
    ctrlpts_sizes = []
    for file in os.listdir(optimizer_dir):
        match = re.search(r'curve_data_(\d+)\.txt', file)
        if match:
            ctrlpts_sizes.append(int(match.group(1)))
    
    return sorted(ctrlpts_sizes)

def load_curve_data(optimizer, ctrlpts_size, base_dir="./AG34/"):
    """
    Load control points and knot vector from curve data file
    
    Parameters:
        optimizer (str): Name of the optimizer folder
        ctrlpts_size (int): Number of control points
        base_dir (str): Base directory path
        
    Returns:
        tuple: (control_points, knot_vector, degree, error)
    """
    file_path = os.path.join(base_dir, optimizer, f"curve_data_{ctrlpts_size}.txt")
    
    if not os.path.exists(file_path):
        print(f"Error: Curve data file '{file_path}' does not exist")
        return None, None, None, None
    
    with open(file_path, 'r') as f:
        content = f.read()
    
    # Extract degree
    degree_match = re.search(r'Degree: (\d+)', content)
    degree = int(degree_match.group(1)) if degree_match else 3
    
    # Extract error
    error_match = re.search(r'Error: ([\d\.e\-]+)', content)
    error = float(error_match.group(1)) if error_match else None
    
    # Extract control points
    control_points = []
    cp_section = re.search(r'Control points:(.*?)Knots:', content, re.DOTALL)
    if cp_section:
        cp_lines = cp_section.group(1).strip().split('\n')
        for line in cp_lines:
            line = line.strip()
            if not line or not (line.startswith('[') or line.startswith('  [')):
                continue
            try:
                # Extract numbers from [x, y] format
                coords = line.strip('[]').split(',')
                if len(coords) == 2:
                    x, y = float(coords[0]), float(coords[1])
                    control_points.append([x, y])
            except (ValueError, IndexError):
                continue
    
    # Extract knot vector
    knot_vector = []
    knot_section = re.search(r'Knots:(.*?)Weights:', content, re.DOTALL)
    if knot_section:
        knot_lines = knot_section.group(1).strip().split('\n')
        for line in knot_lines:
            line = line.strip()
            if not line:
                continue
            try:
                # Extract numbers from the line
                for val in line.strip('[]').replace(',', ' ').split():
                    if val:
                        knot_vector.append(float(val))
            except ValueError:
                continue
    
    return control_points, knot_vector, degree, error

def mouse_wheel_zoom(canvas, ax):
    """Enable zooming with the mouse wheel."""
    def zoom_function(event):
        # Ignore zoom if cursor is outside plot
        if event.xdata is None or event.ydata is None:
            return
            
        # Set zoom factor based on scroll direction
        zoom = 1.2 if event.button == 'down' else 1/1.2 if event.button == 'up' else 1
        
        # Get current axis limits
        xlim, ylim = ax.get_xlim(), ax.get_ylim()
        
        # Calculate position ratios
        x_ratio = (event.xdata - xlim[0]) / (xlim[1] - xlim[0])
        y_ratio = (event.ydata - ylim[0]) / (ylim[1] - ylim[0])
        
        # Set new axis limits
        new_width = (xlim[1] - xlim[0]) * zoom
        new_height = (ylim[1] - ylim[0]) * zoom
        ax.set_xlim([event.xdata - x_ratio * new_width, event.xdata + (1-x_ratio) * new_width])
        ax.set_ylim([event.ydata - y_ratio * new_height, event.ydata + (1-y_ratio) * new_height])
        
        canvas.draw_idle()
        
    canvas.mpl_connect('scroll_event', zoom_function)

class CurvePlotterApp:
    def __init__(self, root):
        self.root = root
        self.root.title("NURBS Curve Plotter")
        self.root.geometry("1000x700")  # Set window size
        
        # Load airfoil data points
        self.points = load_airfoil_dat("AG34.dat")
        
        # Create the main frame
        self.main_frame = ttk.Frame(self.root, padding=10)
        self.main_frame.pack(fill=tk.BOTH, expand=True)
        
        # Create the control frame
        self.control_frame = ttk.Frame(self.main_frame)
        self.control_frame.pack(side=tk.TOP, fill=tk.X, pady=5)
        
        # Create the plot frame
        self.plot_frame = ttk.Frame(self.main_frame)
        self.plot_frame.pack(side=tk.BOTTOM, fill=tk.BOTH, expand=True)
        
        # Get available optimizers
        self.optimizers = get_available_optimizers()
        if not self.optimizers:
            ttk.Label(self.control_frame, text="No optimizer folders found.").pack()
            return
        
        # Create optimizer combobox
        ttk.Label(self.control_frame, text="Optimizer:").pack(side=tk.LEFT, padx=5)
        self.optimizer_var = tk.StringVar()
        self.optimizer_combobox = ttk.Combobox(
            self.control_frame, 
            textvariable=self.optimizer_var,
            values=self.optimizers,
            state="readonly",
            width=20
        )
        self.optimizer_combobox.pack(side=tk.LEFT, padx=5)
        self.optimizer_combobox.current(0)  # Set default to first optimizer
        
        # Create control points combobox
        ttk.Label(self.control_frame, text="Control Points:").pack(side=tk.LEFT, padx=5)
        self.ctrlpts_var = tk.StringVar()
        self.ctrlpts_combobox = ttk.Combobox(
            self.control_frame,
            textvariable=self.ctrlpts_var,
            state="readonly",
            width=10
        )
        self.ctrlpts_combobox.pack(side=tk.LEFT, padx=5)
        
        # Create plot button
        self.plot_button = ttk.Button(
            self.control_frame,
            text="Plot",
            command=self.update_plot
        )
        self.plot_button.pack(side=tk.LEFT, padx=20)
        
        # Add checkbox for showing distance vectors
        self.show_vectors_var = tk.BooleanVar(value=False)
        self.show_vectors_checkbox = ttk.Checkbutton(
            self.control_frame,
            text="Show Distance Vectors",
            variable=self.show_vectors_var,
            command=self.update_plot
        )
        self.show_vectors_checkbox.pack(side=tk.LEFT, padx=5)
        
        # Set up the matplotlib figure
        self.fig = plt.Figure(figsize=(9, 6), dpi=100)
        self.ax = self.fig.add_subplot(111)
        
        # Embed the matplotlib figure in the tkinter window
        self.canvas = FigureCanvasTkAgg(self.fig, self.plot_frame)
        self.canvas.get_tk_widget().pack(fill=tk.BOTH, expand=True)
        
        # Enable mouse wheel zooming
        mouse_wheel_zoom(self.canvas, self.ax)
        
        # Bind the combobox changes
        self.optimizer_combobox.bind("<<ComboboxSelected>>", self.on_optimizer_changed)
        
        # Initialize control points dropdown
        self.update_ctrlpts_combobox()
        
        # Initial plot
        self.update_plot()
    
    def update_ctrlpts_combobox(self):
        """Update the control points dropdown based on the selected optimizer"""
        optimizer = self.optimizer_var.get()
        ctrlpts_sizes = get_available_control_points(optimizer)
        
        self.ctrlpts_combobox["values"] = ctrlpts_sizes
        if ctrlpts_sizes:
            self.ctrlpts_combobox.current(0)  # Set to first value
    
    def on_optimizer_changed(self, event):
        """Handler for optimizer combobox selection change"""
        self.update_ctrlpts_combobox()
    
    def update_plot(self):
        """Update the plot with current selections"""
        optimizer = self.optimizer_var.get()
        ctrlpts_size = int(self.ctrlpts_var.get())
        
        # Clear the current plot
        self.ax.clear()
        
        # Load curve data
        control_points, knot_vector, degree, error = load_curve_data(optimizer, ctrlpts_size)
        
        if not control_points or not knot_vector:
            self.ax.text(0.5, 0.5, f"Error loading curve data for {optimizer}, {ctrlpts_size} control points", 
                   ha='center', va='center')
            self.canvas.draw()
            return
        
        # Create B-spline curve
        curve = BSpline.Curve()
        curve.degree = degree
        curve.ctrlpts = control_points
        curve.knotvector = knot_vector
        curve.delta = 0.0001
        curve.evaluate()
        
        # Convert to NumPy arrays for plotting
        evalpts = np.array(curve.evalpts)
        ctrlpts = np.array(curve.ctrlpts)
        pts = np.array(self.points)
        
        # Calculate error
        point_to_curve_distances = operations.point_curve_distance_batch(obj=curve, points=self.points)
        rms_error = math.sqrt(sum(d[0]**2 for d in point_to_curve_distances) / len(self.points))
        
        # Plot the data
        self.ax.plot(evalpts[:, 0], evalpts[:, 1], color="black", linestyle="-")
        self.ax.plot(ctrlpts[:, 0], ctrlpts[:, 1], color="grey", alpha=0.5, linestyle="--", marker="o", markersize=5)
        self.ax.plot(pts[:, 0], pts[:, 1], linestyle="", color="red", marker="o", markersize=2)
        
        # Plot distance vectors if enabled
        if self.show_vectors_var.get():
            for i, distance_data in enumerate(point_to_curve_distances):
                original_point = self.points[i]
                closest_point = distance_data[2]
                self.ax.plot(
                    [original_point[0], closest_point[0]],
                    [original_point[1], closest_point[1]],
                    color='blue', alpha=0.5, linewidth=0.5
                )
        
        # Set title and formatting
        self.ax.set_title(f"Optimizer: {optimizer}, Control Points: {ctrlpts_size}, Degree: {degree}, Error: {rms_error:.8f}")
        self.ax.axis('equal')

        # Refresh the canvas
        self.canvas.draw()

def main():
    root = tk.Tk()
    app = CurvePlotterApp(root)
    root.mainloop()

if __name__ == "__main__":
    main()